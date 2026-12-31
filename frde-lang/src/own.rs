use crate::{build::{KnownOfTypes, may_drop, no_end_is_noted_for}, defs::*, infer::{Infer, closure}, mir::*, ty::*, util::*};

struct LocalOrPlaceGivenAway {
    place: Place,
    parent: u32,
    kids: Vec<u32>,
    end_of_those_in_it: u32,
}
struct Own<'a> {
    b: &'a mut Body,
    cx: &'a mut Infer,
    known: KnownOfTypes,
    nodes: Vec<LocalOrPlaceGivenAway>,
    locals: Loc,
    words_of_a_set: usize,
    flags: Vec<Option<Loc>>,
    complained_about: Vec<Loc>,
    given_away_somewhere: Vec<Loc>,
}
#[derive(Clone, PartialEq, Debug)]
struct State {
    may_have_a_value: Vec<u64>,
    may_have_none: Vec<u64>,
}
fn bit(v: &[u64], n: u32) -> bool {
    v[n as usize / 64] >> (n % 64) & 1 == 1
}
impl State {
    fn put(&mut self, from: u32, to: u32, there: bool) {
        for n in from..to {
            let (w, m) = (n as usize / 64, 1u64 << (n % 64));
            if there {
                self.may_have_a_value[w] |= m;
                self.may_have_none[w] &= !m;
            } else {
                self.may_have_a_value[w] &= !m;
                self.may_have_none[w] |= m;
            }
        }
    }
    fn join(&mut self, o: &State) -> bool {
        let mut new = false;
        for (a, b) in self.may_have_a_value.iter_mut().zip(&o.may_have_a_value).chain(self.may_have_none.iter_mut().zip(&o.may_have_none)) {
            new |= *b & !*a != 0;
            *a |= b;
        }
        new
    }
}
const NONE: u32 = u32::MAX;

pub fn check_moves_and_settle_drops(b: &mut Body, cx: &mut Infer) {
    let mut o = Own { locals: b.vars.len() as Loc, b, cx, known: KnownOfTypes::default(), nodes: vec![], words_of_a_set: 0, flags: vec![], complained_about: vec![], given_away_somewhere: vec![] };
    if !o.find_nodes() {
        return;
    }
    let n = o.nodes.len();
    o.words_of_a_set = n.div_ceil(64);
    o.flags = vec![None; n];
    let entry = o.flow();
    for i in 0..o.b.blocks.len() {
        if let Some(s) = &entry[i] {
            let mut s = s.clone();
            o.check(i, &mut s);
        }
    }
    o.elaborate(&entry);
}

impl Own<'_> {
    fn ty(&self, p: Place) -> Ty {
        self.b.place_ty(p)
    }
    fn find_nodes(&mut self) -> bool {
        let mut fine = true;
        let mut given: Vec<(Place, Span)> = vec![];
        let mut whole = vec![];
        for b in &self.b.blocks {
            for (s, at) in &b.steps {
                each_value_used(s, &mut |v| if let Val::Move(p) = v { if p.path.is_empty() { whole.push(p.local) } else { given.push((*p, *at)) } });
            }
            if let End::Switch(Val::Move(p), ..) = b.end {
                given.push((p, b.span));
            }
        }
        whole.extend(given.iter().map(|g| g.0.local));
        self.given_away_somewhere = whole;
        let mut trees: Map<Loc, Vec<(Place, Vec<usize>)>> = Map::default();
        for (p, at) in given {
            if !self.can_be_moved_out_of(p, at) {
                fine = false;
                continue;
            }
            let t = trees.entry(p.local).or_insert_with(|| vec![(Place::of(p.local), vec![])]);
            let mut n = 0;
            for i in 0..p.path.len() {
                let q = Place { local: p.local, path: &p.path[..=i] };
                n = match t[n].1.iter().find(|k| t[**k].0.path[i].0 == p.path[i].0) {
                    Some(k) => *k,
                    None => {
                        t.push((q, vec![]));
                        let k = t.len() - 1;
                        t[n].1.push(k);
                        k
                    }
                };
            }
        }
        for l in 0..self.locals {
            // WHY: the number of a local is also that of its node, which is counted on wherever a node is looked for.
            self.nodes.push(LocalOrPlaceGivenAway { place: Place::of(l), parent: NONE, kids: vec![], end_of_those_in_it: l + 1 });
        }
        for (l, t) in &trees {
            fn add(nodes: &mut Vec<LocalOrPlaceGivenAway>, t: &[(Place, Vec<usize>)], i: usize, parent: u32) {
                let n = nodes.len() as u32;
                nodes.push(LocalOrPlaceGivenAway { place: t[i].0, parent, kids: vec![], end_of_those_in_it: 0 });
                nodes[parent as usize].kids.push(n);
                for k in &t[i].1 {
                    add(nodes, t, *k, n);
                }
                nodes[n as usize].end_of_those_in_it = nodes.len() as u32;
            }
            for k in &t[0].1 {
                add(&mut self.nodes, t, *k, *l);
            }
        }
        fine
    }
    fn can_be_moved_out_of(&mut self, p: Place, at: Span) -> bool {
        let mut t = self.b.vars[p.local as usize].ty;
        for (pj, u) in p.path {
            let why = match (*t, pj) {
                (Kind::Adt(a, _), Pj::Deref) if a == a_box() => None,
                (Kind::Ref(..), Pj::Deref) => Some("is only lent"),
                (_, Pj::Deref) => Some("is behind a pointer"),
                (Kind::Array(..), Pj::Nth { .. }) => None,
                (_, Pj::CheckedIndex(_) | Pj::Nth { .. } | Pj::NthLastOfSlice { .. } | Pj::Rest { .. }) => Some("is one of several, and the others would stay"),
                (Kind::Adt(a, _), _) if adt(a).lang.is_none_or(|l| l.str() != "manually_drop") && impls_for(t_drop(), head_of(t)).next().is_some() => Some("is part of something that is needed whole when it's dropped"),
                _ => None,
            };
            if let Some(why) = why {
                let ty = self.ty(p);
                error(at, format!("this `{ty}` can't be moved, because it {why}"));
                return false;
            }
            t = *u;
        }
        true
    }
    fn node_or_closest_around(&self, p: Place) -> (u32, bool) {
        if p.local >= self.locals {
            return (0, false);
        }
        let mut n = p.local;
        let mut t = self.b.vars[p.local as usize].ty;
        for (i, (pj, u)) in p.path.iter().enumerate() {
            // WHY: the fields of a union are the same bytes, so if one is given away, all of it is.
            if matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union) {
                return (n, true);
            }
            t = *u;
            match self.nodes[n as usize].kids.iter().find(|k| self.nodes[**k as usize].place.path[i].0 == *pj) {
                Some(k) => n = *k,
                None => return (n, false),
            }
        }
        (n, true)
    }
    fn span(&self, n: u32) -> (u32, u32) {
        (n, self.nodes[n as usize].end_of_those_in_it)
    }
    fn put(&self, s: &mut State, n: u32, there: bool) {
        // WHY: the nodes of all locals come first, so that of a local isn't next to those of its parts.
        let node = &self.nodes[n as usize];
        s.put(n, n + 1, there);
        if node.place.path.is_empty() {
            if let (Some(a), Some(b)) = (node.kids.first(), node.kids.last()) {
                s.put(*a, self.nodes[*b as usize].end_of_those_in_it, there);
            }
        } else {
            let (a, b) = self.span(n);
            s.put(a, b, there);
        }
    }
    fn all(&self, n: u32) -> impl Iterator<Item = u32> {
        let node = &self.nodes[n as usize];
        let (a, b) = if node.place.path.is_empty() {
            match (node.kids.first(), node.kids.last()) {
                (Some(a), Some(b)) => (*a, self.nodes[*b as usize].end_of_those_in_it),
                _ => (0, 0),
            }
        } else {
            (n + 1, node.end_of_those_in_it)
        };
        std::iter::once(n).chain(a..b)
    }
    fn give(&self, s: &mut State, v: &Val) {
        if let Val::Move(p) = v {
            let (n, exact) = self.node_or_closest_around(*p);
            if exact {
                self.put(s, n, false);
            }
        }
    }
    fn after(&self, s: &mut State, step: &Step) {
        each_value_used(step, &mut |v| self.give(s, v));
        match step {
            Step::Set(p, _) | Step::Call(p, ..) => {
                let (n, exact) = self.node_or_closest_around(*p);
                if exact {
                    self.put(s, n, true);
                }
            }
            Step::Drop(p) | Step::FreeEmptiedBox(p) => {
                let (n, exact) = self.node_or_closest_around(*p);
                if exact {
                    self.put(s, n, false);
                }
            }
            Step::Dead(l) => self.put(s, *l, false),
            _ => {}
        }
    }
    fn flow(&mut self) -> Vec<Option<State>> {
        let mut entry: Vec<Option<State>> = vec![None; self.b.blocks.len()];
        let mut s = State { may_have_a_value: vec![0; self.words_of_a_set], may_have_none: vec![!0; self.words_of_a_set] };
        for p in self.b.param_locals() {
            self.put(&mut s, p, true);
        }
        entry[0] = Some(s);
        let mut todo = vec![0u32];
        let mut queued = vec![false; self.b.blocks.len()];
        while let Some(i) = todo.pop() {
            queued[i as usize] = false;
            let mut s = entry[i as usize].clone().unwrap();
            for (step, _) in &self.b.blocks[i as usize].steps {
                self.after(&mut s, step);
            }
            self.b.blocks[i as usize].end.each(|t| {
                let new = match &mut entry[t as usize] {
                    Some(e) => e.join(&s),
                    e => {
                        *e = Some(s.clone());
                        true
                    }
                };
                if new && !std::mem::replace(&mut queued[t as usize], true) {
                    todo.push(t);
                }
            });
        }
        entry
    }

    fn may_be_gone(&self, s: &State, p: Place, or_a_part: bool) -> bool {
        let (n, exact) = self.node_or_closest_around(p);
        if bit(&s.may_have_none, n) {
            return true;
        }
        if exact {
            return or_a_part && self.all(n).any(|n| bit(&s.may_have_none, n));
        }
        // WHY: only a part of this list can be gone, but an index can lead to just that one, to something in it, or to something that has
        // it in it.
        let i = self.nodes[n as usize].place.path.len();
        let len = array_len(self.ty(Place { local: p.local, path: &p.path[..i] }));
        let part = |k: u32| self.nodes[k as usize].place.path[i].0;
        matches!(p.path[i].0, Pj::CheckedIndex(_) | Pj::Rest { .. }) && self.nodes[n as usize].kids.iter().any(|k| part(*k).overlap_in_one_list(p.path[i].0, len) != Overlap::Never && self.all(*k).any(|n| bit(&s.may_have_none, n)))
    }
    fn look(&mut self, s: &State, p: Place, or_a_part: bool, at: Span) {
        if !self.may_be_gone(s, p, or_a_part) || self.complained_about.contains(&p.local) {
            return;
        }
        self.complained_about.push(p.local);
        let v = self.b.vars[p.local as usize];
        let name = v.name.map_or("this value".to_string(), |n| format!("`{n}`"));
        let why = if self.given_away_somewhere.contains(&p.local) { "was given away before" } else { "may not have a value yet" };
        error(at, format!("{name} {why}"));
    }
    fn has_to_be_mutable(&mut self, p: Place, at: Span) {
        let v = self.b.vars[p.local as usize];
        let mut lent = false;
        for i in (0..p.path.len()).rev() {
            let (pj, _) = p.path[i];
            let around = if i == 0 { v.ty } else { p.path[i - 1].1 };
            match (pj, *around) {
                (Pj::Deref, Kind::Ptr(true, _)) => return,
                (Pj::Deref, Kind::Ref(false, _) | Kind::Ptr(false, _)) => return error(at, format!("this can't be changed through a `{around}`")),
                (Pj::Deref, Kind::Ref(true, _)) => lent = true,
                _ => {}
            }
        }
        if !lent && !v.mutable && !self.complained_about.contains(&p.local) {
            self.complained_about.push(p.local);
            let name = v.name.map_or("this", |n| n.str());
            error(at, format!("`{name}` can't be changed, because it isn't declared as `mut {name}`"));
        }
    }
    fn check(&mut self, i: usize, s: &mut State) {
        let steps = std::mem::take(&mut self.b.blocks[i].steps);
        for (step, at) in &steps {
            let at = *at;
            let mut vals = vec![];
            each_value_used(step, &mut |v| vals.push(*v));
            for v in vals {
                if let Val::Copy(p) | Val::Move(p) = v {
                    self.look(s, p, true, at);
                }
                self.give(s, &v);
            }
            match step {
                Step::Set(_, Rv::Ref(_, p) | Rv::Raw(_, p) | Rv::Len(p) | Rv::VariantIndex(p)) => self.look(s, *p, !matches!(step, Step::Set(_, Rv::Len(_))), at),
                Step::CheckIndex { list: p, .. } => self.look(s, *p, false, at),
                _ => {}
            }
            if let Step::Set(_, Rv::Ref(true, p) | Rv::Raw(true, p)) = step {
                self.has_to_be_mutable(*p, at);
            }
            if let Step::Set(p, _) | Step::Call(p, ..) = step {
                // WHY: `let x; x = 1;` gives `x` its first value, and needs no `mut`.
                if !p.path.is_empty() || bit(&s.may_have_a_value, p.local) && !no_end_is_noted_for(self.b.vars[p.local as usize].ty) {
                    self.has_to_be_mutable(*p, at);
                }
                if !p.path.is_empty() {
                    match self.node_or_closest_around(*p) {
                        (_, false) => self.look(s, *p, false, at),
                        (n, true) => if let Some(around) = self.nodes.get(self.nodes[n as usize].parent as usize) {
                            self.look(s, around.place, false, at);
                        },
                    }
                }
            }
            self.after(s, step);
        }
        if let End::Switch(Val::Copy(p), ..) = self.b.blocks[i].end {
            self.look(s, p, true, if self.b.blocks[i].span.0 == 0 { self.b.vars[p.local as usize].span } else { self.b.blocks[i].span });
        }
        self.b.blocks[i].steps = steps;
    }

    fn elaborate(&mut self, entry: &[Option<State>]) {
        let drops = self.b.blocks.iter().any(|b| b.steps.iter().any(|s| matches!(s.0, Step::Drop(_))));
        if !drops {
            return;
        }
        let n = self.b.blocks.len();
        for i in 0..n {
            let Some(s) = &entry[i] else { continue };
            let mut s = s.clone();
            let steps = std::mem::take(&mut self.b.blocks[i].steps);
            let end = std::mem::replace(&mut self.b.blocks[i].end, End::Never);
            let mut at = i;
            for (step, span) in steps {
                match step {
                    Step::Drop(p) => {
                        let (n, exact) = self.node_or_closest_around(p);
                        if exact {
                            self.drop_what_is_left(&mut at, &s, n, p, span);
                        } else {
                            let t = self.ty(p);
                            if may_drop(self.cx, &mut self.known, t) {
                                self.b.blocks[at].steps.push((step, span));
                            }
                        }
                    }
                    _ => self.b.blocks[at].steps.push((step, span)),
                }
                self.after(&mut s, &step);
            }
            self.b.blocks[at].end = end;
        }
        if self.flags.iter().all(|f| f.is_none()) {
            return;
        }
        for i in 0..self.b.blocks.len() {
            let steps = std::mem::take(&mut self.b.blocks[i].steps);
            let mut out = Vec::with_capacity(steps.len() + 4);
            if i == 0 {
                for n in 0..self.nodes.len() {
                    if let Some(f) = self.flags[n] {
                        let there = self.b.param_locals().contains(&self.nodes[n].place.local);
                        out.push(flag(f, there));
                    }
                }
            }
            for (step, span) in steps {
                let mut later = vec![];
                each_value_used(&step, &mut |v| {
                    if let Val::Move(p) = v {
                        if let (n, true) = self.node_or_closest_around(*p) {
                            self.all(n).for_each(|n| if let Some(f) = self.flags[n as usize] { later.push(flag(f, false)) });
                        }
                    }
                });
                let (p, there) = match step {
                    Step::Set(p, _) | Step::Call(p, ..) => (Some(p), true),
                    Step::Dead(l) => (Some(Place::of(l)), false),
                    Step::Drop(p) => (Some(p), false),
                    _ => (None, false),
                };
                if let Some((n, true)) = p.map(|p| self.node_or_closest_around(p)) {
                    self.all(n).for_each(|n| if let Some(f) = self.flags[n as usize] { later.push(flag(f, there)) });
                }
                out.push((step, span));
                out.extend(later);
            }
            self.b.blocks[i].steps = out;
        }
    }
    fn when(&mut self, at: &mut usize, s: &State, n: u32, span: Span, f: impl FnOnce(&mut Self, &mut usize)) {
        if !bit(&s.may_have_a_value, n) {
            return;
        }
        if !bit(&s.may_have_none, n) {
            return f(self, at);
        }
        let l = match self.flags[n as usize] {
            Some(l) => l,
            None => {
                self.b.vars.push(Var { ty: Ty::bool(), name: None, mutable: true, span });
                let l = self.b.vars.len() as Loc - 1;
                self.flags[n as usize] = Some(l);
                l
            }
        };
        let (yes, on) = (self.block(), self.block());
        self.b.blocks[*at].end = End::Switch(Val::Copy(Place::of(l)), Ty::bool(), keep_all(vec![(0, on)]), yes);
        let mut inner = yes as usize;
        f(self, &mut inner);
        self.b.blocks[inner].end = End::Goto(on);
        *at = on as usize;
    }
    fn block(&mut self) -> Blk {
        self.b.blocks.push(Block { steps: vec![], end: End::Never, span: Span(0) });
        self.b.blocks.len() as Blk - 1
    }
    fn drop_all(&mut self, at: usize, p: Place, span: Span) {
        let t = self.ty(p);
        if may_drop(self.cx, &mut self.known, t) {
            self.b.blocks[at].steps.push((Step::Drop(p), span));
        }
    }
    fn drop_what_is_left(&mut self, at: &mut usize, s: &State, n: u32, p: Place, span: Span) {
        let (any, some_gone) = self.all(n).fold((false, false), |(a, b), n| (a | bit(&s.may_have_a_value, n), b | bit(&s.may_have_none, n)));
        if !any {
            return;
        }
        if !some_gone || self.nodes[n as usize].kids.is_empty() {
            return self.when(at, s, n, span, |o, at| o.drop_all(*at, p, span));
        }
        let ty = self.ty(p);
        let kids = self.nodes[n as usize].kids.clone();
        let kid = |o: &Self, pj: Pj| kids.iter().copied().find(|k| o.nodes[*k as usize].place.path.last().unwrap().0 == pj);
        let drop_fields_still_there = |o: &mut Self, at: &mut usize, of: Place, from: &[u32], tys: Vec<Ty>| {
            for (i, t) in tys.into_iter().enumerate() {
                let q = of.field(i as u32, t);
                match from.iter().copied().find(|k| o.nodes[*k as usize].place.path.last().unwrap().0 == Pj::Field(i as u32)) {
                    Some(k) => o.drop_what_is_left(at, s, k, q, span),
                    None if may_drop(o.cx, &mut o.known, t) => o.when(at, s, n, span, |o, at| o.drop_all(*at, q, span)),
                    None => {}
                }
            }
        };
        match *ty {
            Kind::Adt(a, _) if a == a_box() => {
                let k = kids[0];
                let t = self.nodes[k as usize].place.path.last().unwrap().1;
                self.drop_what_is_left(at, s, k, p.deref(t), span);
                self.when(at, s, n, span, |o, at| o.b.blocks[*at].steps.push((Step::FreeEmptiedBox(p), span)));
            }
            Kind::Tuple(l) => drop_fields_still_there(self, at, p, &kids, l.to_vec()),
            Kind::Closure(c, args) => {
                let l = closure(c).holds.get().unwrap().iter().map(|t| t.subst(args)).collect();
                drop_fields_still_there(self, at, p, &kids, l)
            }
            Kind::Adt(a, args) if adt(a).shape != Shape::Enum => {
                let l = field_types(a)[0].iter().map(|t| self.cx.normal(t.subst(args), span)).collect();
                drop_fields_still_there(self, at, p, &kids, l)
            }
            Kind::Adt(a, args) => {
                let mut other_variants_drop_something = false;
                for v in 0..adt(a).variants.len() as u32 {
                    if kid(self, Pj::AsVariant(v)).is_none() {
                        for t in &field_types(a)[v as usize] {
                            let t = self.cx.normal(t.subst(args), span);
                            other_variants_drop_something |= may_drop(self.cx, &mut self.known, t);
                        }
                    }
                }
                let mut todo = vec![];
                for k in &kids {
                    let Pj::AsVariant(v) = self.nodes[*k as usize].place.path.last().unwrap().0 else { continue };
                    let tys: Vec<Ty> = field_types(a)[v as usize].iter().map(|t| self.cx.normal(t.subst(args), span)).collect();
                    let inner = self.nodes[*k as usize].kids.clone();
                    let left = (0..tys.len()).any(|i| match inner.iter().find(|k| self.nodes[**k as usize].place.path.last().unwrap().0 == Pj::Field(i as u32)) {
                        Some(k) => self.all(*k).any(|n| bit(&s.may_have_a_value, n)),
                        None => may_drop(self.cx, &mut self.known, tys[i]),
                    });
                    if left {
                        todo.push((v, inner, tys));
                    }
                }
                if todo.is_empty() && !other_variants_drop_something {
                    return;
                }
                self.when(at, s, n, span, |o, at| {
                    o.b.vars.push(Var { ty: Ty::int(Int::Isize), name: None, mutable: true, span });
                    let d = o.b.vars.len() as Loc - 1;
                    o.b.blocks[*at].steps.push((Step::Set(Place::of(d), Rv::VariantIndex(p)), span));
                    let from = *at;
                    let on = o.block();
                    let mut to = vec![];
                    for (v, inner, tys) in todo {
                        let b = o.block();
                        to.push((v as i128, b));
                        let mut here = b as usize;
                        drop_fields_still_there(o, &mut here, p.to(Pj::AsVariant(v), ty), &inner, tys);
                        o.b.blocks[here].end = End::Goto(on);
                    }
                    let taken: Vec<u32> = kids.iter().filter_map(|k| if let Pj::AsVariant(v) = o.nodes[*k as usize].place.path.last().unwrap().0 { Some(v) } else { None }).collect();
                    for v in taken {
                        if !to.iter().any(|t| t.0 == v as i128) {
                            to.push((v as i128, on));
                        }
                    }
                    let other = if other_variants_drop_something {
                        let b = o.block();
                        o.drop_all(b as usize, p, span);
                        o.b.blocks[b as usize].end = End::Goto(on);
                        b
                    } else {
                        on
                    };
                    o.b.blocks[from].end = End::Switch(Val::Copy(Place::of(d)), Ty::int(Int::Isize), keep_all(to), other);
                    *at = on as usize;
                });
            }
            Kind::Array(e, len) => {
                let Kind::Const(len) = *len else { return };
                for i in 0..len as u64 {
                    let q = p.to(Pj::Nth { at: i, len_at_least: 0 }, e);
                    match self.node_or_closest_around(q) {
                        (k, true) => self.drop_what_is_left(at, s, k, q, span),
                        _ => self.when(at, s, n, span, |o, at| o.drop_all(*at, q, span)),
                    }
                }
            }
            _ => {}
        }
    }
}
fn flag(f: Loc, there: bool) -> (Step, Span) {
    (Step::Set(Place::of(f), Rv::Use(Val::Con(Con::int(there as i128), Ty::bool()))), Span(0))
}
