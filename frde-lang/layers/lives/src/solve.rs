use frde_base::*;
use frde_form::ty::*;

type Nr = u32;
type World = u32;
type AllOf = Vec<Nr>;
type IsNew = bool;
type WithAssocs = bool;

pub const FOREVER: Nr = 0;
pub const OUTERMOST: World = 0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Is {
    Forever,
    Given,
    Arbitrary,
    ToFind,
    NamedType,
}
struct Node {
    is: Is,
    world: World,
    ty: Ty,
    lasts_if_one_of: Vec<AllOf>,
}
struct OutlivesOnceDecided {
    ty: Ty,
    with_assocs: WithAssocs,
    if_one_lasts: Vec<Nr>,
    or_if_all_last: Option<AllOf>,
    than: Nr,
    at: Span,
}
struct Known {
    long: Nr,
    short: Nr,
    world: World,
}
pub struct Wrong {
    pub what: Nr,
    pub should_outlive: Nr,
    pub at: Span,
}
// WHY: what has to be so for any lifetime is a world of its own. It sees the worlds around it, but nothing around it can depend
// on what is in it, and what is known in it says nothing outside.
pub struct Rules {
    nodes: Vec<Node>,
    world_around: Vec<World>,
    types: Map<(Ty, WithAssocs), Nr>,
    must_outlive: Vec<Vec<(Nr, Span)>>,
    undecided: Vec<OutlivesOnceDecided>,
    known: Vec<Known>,
    pub impossible: Vec<(Span, String)>,
}

impl Rules {
    pub fn new() -> Rules {
        let forever = Node { is: Is::Forever, world: OUTERMOST, ty: mk(Kind::At(Life::Static)), lasts_if_one_of: vec![] };
        Rules { nodes: vec![forever], world_around: vec![OUTERMOST], types: Map::default(), must_outlive: vec![vec![]], undecided: vec![], known: vec![], impossible: vec![] }
    }
    fn add(&mut self, is: Is, world: World, ty: Ty) -> Nr {
        self.nodes.push(Node { is, world, ty, lasts_if_one_of: vec![] });
        self.must_outlive.push(vec![]);
        self.nodes.len() as Nr - 1
    }
    pub fn new_life(&mut self, is: Is, world: World) -> Ty {
        let n = self.nodes.len() as Nr;
        let ty = mk(Kind::At(match is {
            Is::Given => Life::Given(n),
            Is::Arbitrary => Life::Arbitrary(n),
            _ => Life::ToFind(n),
        }));
        self.add(is, world, ty);
        ty
    }
    pub fn named_type(&mut self, ty: Ty, with_assocs: WithAssocs) -> (Nr, IsNew) {
        if let Some(n) = self.types.get(&(ty, with_assocs)) {
            return (*n, false);
        }
        // WHY: one of its lifetimes is in all worlds that the others are in, so there is an innermost one.
        let mut innermost = OUTERMOST;
        ty.walk(&mut |t| if t.is_life() && !t.has(FOR) {
            let world = self.world_of(self.life(t));
            innermost = if self.sees(world, innermost) { world } else { innermost };
        });
        let n = self.add(Is::NamedType, innermost, ty);
        self.types.insert((ty, with_assocs), n);
        (n, true)
    }
    pub fn lasts_if(&mut self, n: Nr, all_of: AllOf) {
        self.nodes[n as usize].lasts_if_one_of.push(all_of);
    }
    pub fn life(&self, t: Ty) -> Nr {
        match *t {
            Kind::At(Life::Given(n) | Life::Arbitrary(n) | Life::ToFind(n)) => n,
            Kind::At(Life::Static) => FOREVER,
            _ => unreachable!("{t} isn't a lifetime here"),
        }
    }
    pub fn is(&self, n: Nr) -> Is {
        self.nodes[n as usize].is
    }
    pub fn ty(&self, n: Nr) -> Ty {
        self.nodes[n as usize].ty
    }
    pub fn world_of(&self, n: Nr) -> World {
        self.nodes[n as usize].world
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn new_world_in(&mut self, around: World) -> World {
        self.world_around.push(around);
        self.world_around.len() as World - 1
    }
    pub fn must_outlive(&mut self, a: Nr, b: Nr, at: Span) {
        if a != b && a != FOREVER && !self.must_outlive[a as usize].iter().any(|r| r.0 == b) {
            self.must_outlive[a as usize].push((b, at));
        }
    }
    pub fn must_outlive_once_decided(&mut self, ty: Ty, with_assocs: WithAssocs, if_one_lasts: Vec<Nr>, or_if_all_last: Option<AllOf>, than: Nr, at: Span) {
        self.undecided.push(OutlivesOnceDecided { ty, with_assocs, if_one_lasts, or_if_all_last, than, at });
    }
    pub fn know(&mut self, long: Nr, short: Nr, world: World) {
        if long != short && long != FOREVER && !self.known.iter().any(|k| (k.long, k.short, k.world) == (long, short, world)) {
            self.known.push(Known { long, short, world });
        }
    }

    fn sees(&self, mut world: World, other: World) -> bool {
        while world > other {
            world = self.world_around[world as usize];
        }
        world == other
    }
    fn outlived_by(&self, a: Nr, seen_from: [World; 2]) -> Vec<Nr> {
        let mut all = vec![a];
        let mut i = 0;
        while i < all.len() {
            for k in &self.known {
                if k.long == all[i] && !all.contains(&k.short) && (self.sees(seen_from[0], k.world) || self.sees(seen_from[1], k.world)) {
                    all.push(k.short);
                }
            }
            i += 1;
        }
        all
    }
    fn is_known(&self, a: Nr, b: Nr) -> bool {
        enum Reason {
            Shown,
            NotYet { outlives: Vec<Nr> },
        }
        let mut all = vec![a];
        let mut reasons: Vec<Reason> = vec![];
        while reasons.len() < all.len() {
            let n = all[reasons.len()];
            let outlives = self.outlived_by(n, [self.world_of(n), self.world_of(b)]);
            if outlives.contains(&b) || outlives.contains(&FOREVER) {
                if n == a {
                    return true;
                }
                reasons.push(Reason::Shown);
                continue;
            }
            for m in outlives.iter().flat_map(|n| self.nodes[*n as usize].lasts_if_one_of.iter().flatten()) {
                if !all.contains(m) {
                    all.push(*m);
                }
            }
            reasons.push(Reason::NotYet { outlives });
        }
        // WHY: from those that are shown upwards, because two that are only a reason for each other show nothing.
        loop {
            let shown = |n: &Nr| all.iter().position(|m| m == n).is_some_and(|i| matches!(reasons[i], Reason::Shown));
            let follows = |r: &Reason| match r {
                Reason::Shown => false,
                Reason::NotYet { outlives } => outlives.iter().any(|n| self.nodes[*n as usize].lasts_if_one_of.iter().any(|all_of| all_of.iter().all(shown))),
            };
            let Some(i) = reasons.iter().position(follows) else { return false };
            if i == 0 {
                return true;
            }
            reasons[i] = Reason::Shown;
        }
    }
    fn any_of_these_outlives(&self, arbitrary: Nr, seen_from: World) -> Vec<Nr> {
        let (mut all, mut out) = (vec![arbitrary], vec![]);
        let mut i = 0;
        while i < all.len() {
            for k in &self.known {
                if k.short == all[i] && !all.contains(&k.long) && self.sees(self.world_of(arbitrary), k.world) {
                    if self.sees(seen_from, self.world_of(k.long)) { out.push(k.long) } else { all.push(k.long) }
                }
            }
            i += 1;
        }
        out
    }

    pub fn all_to_outlive(&self, from: Nr) -> Vec<(Nr, Span)> {
        let world = self.world_of(from);
        let mut found = vec![false; self.nodes.len()];
        found[from as usize] = true;
        let mut out = vec![(from, Span(0))];
        let mut out_of_sight = vec![false];
        let mut arbitrary_out_of_sight = vec![];
        let mut i = 0;
        loop {
            if i == out.len() {
                // WHY: only now, because any one that outlives it is enough, and that can be one that had to be outlived anyway.
                let Some((m, at)) = arbitrary_out_of_sight.pop() else { break };
                let enough = self.any_of_these_outlives(m, world);
                if !enough.iter().any(|k| found[*k as usize]) {
                    let k = enough.first().copied().unwrap_or(FOREVER);
                    if !std::mem::replace(&mut found[k as usize], true) {
                        out.push((k, at));
                        out_of_sight.push(false);
                    }
                }
                continue;
            }
            let (n, first_at) = out[i];
            for (m, here) in &self.must_outlive[n as usize] {
                let at = if first_at.0 == 0 { *here } else { first_at };
                let hidden = self.is(*m) == Is::Arbitrary && !self.sees(world, self.world_of(*m));
                if hidden && !self.is_known(from, *m) && !arbitrary_out_of_sight.iter().any(|x: &(Nr, Span)| x.0 == *m) {
                    arbitrary_out_of_sight.push((*m, at));
                }
                if !std::mem::replace(&mut found[*m as usize], true) {
                    out.push((*m, at));
                    out_of_sight.push(hidden);
                }
            }
            i += 1;
        }
        let mut out_of_sight = out_of_sight.into_iter();
        out.retain(|_| !out_of_sight.next().unwrap());
        out
    }
    fn has_to_be_the_same_as(&self, n: Nr) -> Option<Nr> {
        if self.is(n) != Is::ToFind {
            return Some(n);
        }
        let all = self.all_to_outlive(n);
        if all.iter().any(|x| x.0 == FOREVER) {
            return Some(FOREVER);
        }
        all.into_iter().map(|x| x.0).find(|o| self.is(*o) != Is::ToFind && self.all_to_outlive(*o).iter().any(|x| x.0 == n))
    }
    fn decide(&mut self, number: &mut dyn FnMut(&mut Rules, Ty, WithAssocs) -> Nr) {
        for u in std::mem::take(&mut self.undecided) {
            if u.if_one_lasts.iter().any(|s| *s == FOREVER || *s == u.than || self.all_to_outlive(*s).iter().any(|x| x.0 == u.than)) {
                continue;
            }
            let mut decided = true;
            let ty = u.ty.fold(&mut |t| if t.is_life() && !t.has(FOR) {
                let n = self.has_to_be_the_same_as(self.life(t));
                decided &= n.is_some();
                n.map(|n| self.ty(n))
            } else {
                (!t.has(LIFE)).then_some(t)
            });
            if decided {
                let n = number(self, ty, u.with_assocs);
                if !self.is_known(n, u.than) && !self.all_last(&u) {
                    self.must_outlive(n, u.than, u.at);
                }
            } else if let Some(all) = &u.or_if_all_last {
                all.iter().for_each(|n| self.must_outlive(*n, u.than, u.at));
            } else {
                self.impossible.push((u.at, format!("nothing says how long a `{}` lasts", u.ty.without_lives())));
            }
        }
    }
    fn all_last(&self, u: &OutlivesOnceDecided) -> bool {
        u.or_if_all_last.as_ref().is_some_and(|l| l.iter().all(|n| self.is_known(*n, u.than) || self.all_to_outlive(*n).iter().any(|x| x.0 == u.than)))
    }
    pub fn all_wrong(&mut self, number: &mut dyn FnMut(&mut Rules, Ty, WithAssocs) -> Nr) -> Vec<Wrong> {
        self.decide(number);
        let mut wrong = vec![];
        for a in 1..self.nodes.len() as Nr {
            if self.is(a) == Is::ToFind || self.must_outlive[a as usize].is_empty() {
                continue;
            }
            let mut outlived_through_others: Option<Vec<Nr>> = None;
            for (b, at) in self.all_to_outlive(a) {
                let can_be_as_short_as_a = self.is(b) == Is::ToFind && self.sees(self.world_of(b), self.world_of(a));
                if a == b || can_be_as_short_as_a || self.is(b) != Is::ToFind && self.is_known(a, b) {
                    continue;
                }
                let through_others = outlived_through_others.get_or_insert_with(|| {
                    let w = self.world_of(a);
                    self.outlived_by(a, [w, w])[1..].iter().filter(|k| self.is(**k) == Is::ToFind).flat_map(|k| self.all_to_outlive(*k)).map(|x| x.0).collect()
                });
                if !through_others.contains(&b) {
                    wrong.push(Wrong { what: a, should_outlive: b, at });
                }
            }
        }
        wrong
    }
    pub fn print(&self) {
        for (n, r) in self.must_outlive.iter().enumerate().filter(|r| !r.1.is_empty()) {
            eprintln!("  {} (in {}) lasts as long as {:?}", self.ty(n as Nr), self.world_of(n as Nr), r.iter().map(|r| self.ty(r.0)).collect::<Vec<_>>());
        }
        self.known.iter().for_each(|k| eprintln!("  fact: {} lasts as long as {}, in {}", self.ty(k.long), self.ty(k.short), k.world));
    }
}
