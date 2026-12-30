//! Whether all rules about lifetimes can hold together.
//!
//! A lifetime is a number here, and so is a type of which it isn't known what is in it. A rule says that one lasts at least
//! as long as another, and a fact says the same of what is known without showing it. Something that has to hold for any
//! lifetime is a world of its own: it sees what is around it, but nothing around it can depend on it, and what is known in
//! it says nothing outside.
use frde_base::*;
use frde_form::ty::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Is {
    Forever,
    /// By whoever uses this. It lasts until after the end.
    Given,
    /// It stands for all that there are.
    All,
    /// To be found out: as short as the rules allow.
    Open,
    /// A type that is only a name here.
    Type,
}
struct Node {
    is: Is,
    world: u32,
    ty: Ty,
    /// It lasts at least as long as all of one of these do. That's so for the type of a trait.
    from: Vec<Vec<u32>>,
}
/// The type of a trait has to last, but it depends on the solution which type that is.
struct Unsure {
    ty: Ty,
    given: bool,
    /// It's fine if one of these lasts so long.
    said: Vec<u32>,
    /// Or if all of these do.
    from: Option<Vec<u32>>,
    than: u32,
    at: Span,
}
/// A rule that doesn't hold: nothing says that the first lasts as long as the second.
pub struct Wrong {
    pub a: u32,
    pub b: u32,
    pub at: Span,
}
pub struct Rules {
    nodes: Vec<Node>,
    /// The world around each.
    worlds: Vec<u32>,
    types: Map<(Ty, bool), u32>,
    /// For each, what it has to last as long as.
    rules: Vec<Vec<(u32, Span)>>,
    unsure: Vec<Unsure>,
    /// The first lasts as long as the second, in this world.
    facts: Vec<(u32, u32, u32)>,
    /// What can't be shown, whatever the lifetimes are.
    pub never: Vec<(Span, String)>,
}

impl Rules {
    pub fn new() -> Rules {
        let forever = Node { is: Is::Forever, world: 0, ty: mk(Kind::At(Life::Static)), from: vec![] };
        Rules { nodes: vec![forever], worlds: vec![0], types: Map::default(), rules: vec![vec![]], unsure: vec![], facts: vec![], never: vec![] }
    }

    // ---- Writing them down ----

    pub fn add(&mut self, is: Is, world: u32) -> Ty {
        let n = self.nodes.len() as u32;
        let ty = mk(Kind::At(match is {
            Is::Given => Life::Given(n),
            Is::All => Life::Arbitrary(n),
            _ => Life::ToFind(n),
        }));
        self.nodes.push(Node { is, world, ty, from: vec![] });
        self.rules.push(vec![]);
        ty
    }
    /// The number of a type that is only a name here, for just a value of it or with all that it gives, and whether it's a new one.
    pub fn name(&mut self, ty: Ty, given: bool) -> (u32, bool) {
        if let Some(n) = self.types.get(&(ty, given)) {
            return (*n, false);
        }
        let n = self.nodes.len() as u32;
        let mut world = 0;
        // Of the lifetimes in it, one is in all worlds that the others are in. Those of a `for<..>` in here aren't in any.
        ty.walk(&mut |t| if t.is_life() && !t.has(FOR) {
            let w = self.nodes[self.life(t) as usize].world;
            world = if self.sees(w, world) { w } else { world };
        });
        self.nodes.push(Node { is: Is::Type, world, ty, from: vec![] });
        self.rules.push(vec![]);
        self.types.insert((ty, given), n);
        (n, true)
    }
    pub fn is_from(&mut self, n: u32, from: Vec<u32>) {
        self.nodes[n as usize].from.push(from);
    }
    pub fn life(&self, t: Ty) -> u32 {
        match *t {
            Kind::At(Life::Given(n) | Life::Arbitrary(n) | Life::ToFind(n)) => n,
            Kind::At(Life::Static) => 0,
            _ => unreachable!("{t} isn't a lifetime here"),
        }
    }
    pub fn is(&self, n: u32) -> Is {
        self.nodes[n as usize].is
    }
    pub fn ty(&self, n: u32) -> Ty {
        self.nodes[n as usize].ty
    }
    pub fn world_of(&self, n: u32) -> u32 {
        self.nodes[n as usize].world
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    /// A new world in this one.
    pub fn inside(&mut self, world: u32) -> u32 {
        self.worlds.push(world);
        self.worlds.len() as u32 - 1
    }
    pub fn lasts(&mut self, a: u32, b: u32, at: Span) {
        // What lasts forever lasts as long as anything.
        if a != b && a != 0 && !self.rules[a as usize].iter().any(|r| r.0 == b) {
            self.rules[a as usize].push((b, at));
        }
    }
    pub fn unsure(&mut self, ty: Ty, given: bool, said: Vec<u32>, from: Option<Vec<u32>>, than: u32, at: Span) {
        self.unsure.push(Unsure { ty, given, said, from, than, at });
    }
    pub fn know(&mut self, a: u32, b: u32, world: u32) {
        if a != b && a != 0 && !self.facts.contains(&(a, b, world)) {
            self.facts.push((a, b, world));
        }
    }

    // ---- What is known ----

    /// Whether this world is the other one, or in it.
    fn sees(&self, mut world: u32, other: u32) -> bool {
        while world > other {
            world = self.worlds[world as usize];
        }
        world == other
    }
    /// All that `a` is known to last as long as, for someone in one of these two worlds.
    fn least(&self, a: u32, w: u32, v: u32) -> Vec<u32> {
        let mut all = vec![a];
        let mut i = 0;
        while i < all.len() {
            for (x, y, world) in &self.facts {
                if *x == all[i] && !all.contains(y) && (self.sees(w, *world) || self.sees(v, *world)) {
                    all.push(*y);
                }
            }
            i += 1;
        }
        all
    }
    fn known(&self, a: u32, b: u32) -> bool {
        // All that can be a reason, and what each lasts as long as. One can be a reason for many, or lead to itself.
        let mut all = vec![a];
        let mut least: Vec<Option<Vec<u32>>> = vec![];
        while least.len() < all.len() {
            let n = all[least.len()];
            let l = self.least(n, self.world_of(n), self.world_of(b));
            if l.contains(&b) || l.contains(&0) {
                if n == a {
                    return true;
                }
                least.push(None);
                continue;
            }
            for m in l.iter().flat_map(|n| self.nodes[*n as usize].from.iter().flatten()) {
                if !all.contains(m) {
                    all.push(*m);
                }
            }
            least.push(Some(l));
        }
        // Those that are known, until no more follow from them. Nothing is a reason for itself.
        loop {
            let is = |n: &u32| all.iter().position(|m| m == n).is_some_and(|i| least[i].is_none());
            let Some(i) = (0..all.len()).find(|i| least[*i].as_ref().is_some_and(|l| l.iter().any(|n| self.nodes[*n as usize].from.iter().any(|f| f.iter().all(is))))) else { return false };
            if i == 0 {
                return true;
            }
            least[i] = None;
        }
    }
    /// Whoever can't see `a`, which stands for any lifetime, lasts as long as all of them if it lasts as long as one of these.
    fn cover(&self, a: u32, world: u32) -> Vec<u32> {
        let (mut all, mut out) = (vec![a], vec![]);
        let mut i = 0;
        while i < all.len() {
            for (x, y, w) in &self.facts {
                if *y == all[i] && !all.contains(x) && self.sees(self.world_of(a), *w) {
                    // What is around those that it does see says nothing more.
                    if self.sees(world, self.world_of(*x)) { out.push(*x) } else { all.push(*x) }
                }
            }
            i += 1;
        }
        out
    }

    // ---- What follows ----

    /// All that `from` has to last as long as, and where that was said first.
    pub fn reach(&self, from: u32) -> Vec<(u32, Span)> {
        let world = self.world_of(from);
        let mut seen = vec![false; self.nodes.len()];
        seen[from as usize] = true;
        let mut out = vec![(from, Span(0))];
        let mut unseen = vec![false];
        // Those that it doesn't see and has to last as long as.
        let mut all = vec![];
        let mut i = 0;
        loop {
            if i == out.len() {
                // If it lasts as long as one of those that are known to last so long, that's enough. Which one is only clear once
                // the rest is.
                let Some((m, at)) = all.pop() else { break };
                let cover = self.cover(m, world);
                if !cover.iter().any(|k| seen[*k as usize]) {
                    let k = cover.first().copied().unwrap_or(0);
                    if !std::mem::replace(&mut seen[k as usize], true) {
                        out.push((k, at));
                        unseen.push(false);
                    }
                }
                continue;
            }
            let (n, at) = out[i];
            for (m, here) in &self.rules[n as usize] {
                let at = if at.0 == 0 { *here } else { at };
                // It can't be the same as something that it doesn't see, so it has to last as long as all that that could be.
                let far = self.is(*m) == Is::All && !self.sees(world, self.world_of(*m));
                if far && !self.known(from, *m) && !all.iter().any(|x: &(u32, Span)| x.0 == *m) {
                    all.push((*m, at));
                }
                if !std::mem::replace(&mut seen[*m as usize], true) {
                    out.push((*m, at));
                    unseen.push(far);
                }
            }
            i += 1;
        }
        let mut unseen = unseen.into_iter();
        out.retain(|_| !unseen.next().unwrap());
        out
    }
    /// The lifetime that is known here and that this one has to be the same as.
    fn same(&self, n: u32) -> Option<u32> {
        if self.is(n) != Is::Open {
            return Some(n);
        }
        let all = self.reach(n);
        if all.iter().any(|x| x.0 == 0) {
            return Some(0);
        }
        all.into_iter().map(|x| x.0).find(|o| self.is(*o) != Is::Open && self.reach(*o).iter().any(|x| x.0 == n))
    }
    /// Now that it's known what the lifetimes are, it's clear for each type of a trait which one it is, or it isn't and all
    /// that it's worked out from has to last.
    fn decide(&mut self, open: &mut dyn FnMut(&mut Rules, Ty, bool) -> u32) {
        for u in std::mem::take(&mut self.unsure) {
            if u.said.iter().any(|s| *s == 0 || *s == u.than || self.reach(*s).iter().any(|x| x.0 == u.than)) {
                continue;
            }
            let mut sure = true;
            let ty = u.ty.fold(&mut |t| if t.is_life() && !t.has(FOR) {
                let n = self.same(self.life(t));
                sure &= n.is_some();
                n.map(|n| self.ty(n))
            } else {
                (!t.has(LIFE)).then_some(t)
            });
            if sure {
                let n = open(self, ty, u.given);
                if !self.known(n, u.than) && !self.all_last(&u) {
                    self.lasts(n, u.than, u.at);
                }
            } else if let Some(from) = &u.from {
                from.iter().for_each(|n| self.lasts(*n, u.than, u.at));
            } else {
                self.never.push((u.at, format!("nothing says how long a `{}` lasts", u.ty.without_lives())));
            }
        }
    }
    fn all_last(&self, u: &Unsure) -> bool {
        u.from.as_ref().is_some_and(|l| l.iter().all(|n| self.known(*n, u.than) || self.reach(*n).iter().any(|x| x.0 == u.than)))
    }
    /// The rules that don't hold. `name` gives a type of a trait a number.
    pub fn solve(&mut self, name: &mut dyn FnMut(&mut Rules, Ty, bool) -> u32) -> Vec<Wrong> {
        self.decide(name);
        let mut wrong = vec![];
        for a in 1..self.nodes.len() as u32 {
            if self.is(a) == Is::Open || self.rules[a as usize].is_empty() {
                continue;
            }
            let mut near: Option<Vec<u32>> = None;
            for (b, at) in self.reach(a) {
                // One that is found out can be as short as `a` needs it, unless it was there before `a`.
                let free = self.is(b) == Is::Open && self.sees(self.world_of(b), self.world_of(a));
                if a == b || free || self.is(b) != Is::Open && self.known(a, b) {
                    continue;
                }
                // It's known to last as long as something that has to last so long.
                let near = near.get_or_insert_with(|| {
                    let w = self.world_of(a);
                    self.least(a, w, w)[1..].iter().filter(|k| self.is(**k) == Is::Open).flat_map(|k| self.reach(*k)).map(|x| x.0).collect()
                });
                if !near.contains(&b) {
                    wrong.push(Wrong { a, b, at });
                }
            }
        }
        wrong
    }
    pub fn tell(&self) {
        for (n, r) in self.rules.iter().enumerate().filter(|r| !r.1.is_empty()) {
            eprintln!("  {} (in {}) lasts as long as {:?}", self.ty(n as u32), self.world_of(n as u32), r.iter().map(|r| self.ty(r.0)).collect::<Vec<_>>());
        }
        self.facts.iter().for_each(|(a, b, w)| eprintln!("  fact: {} lasts as long as {}, in {w}", self.ty(*a), self.ty(*b)));
    }
}
