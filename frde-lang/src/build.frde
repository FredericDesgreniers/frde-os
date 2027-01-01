use frde_lives::Whole;
use crate::{
    ast::BinOp,
    defs::*,
    infer::{as_ctor, FnTrait, From, Has, Infer, closure},
    mono::has_a_drop_of_its_own,
    mir::*,
    tree::*,
    ty::*,
    util::*,
};

#[derive(Clone, Copy, Debug)]
pub struct Capture {
    pub local: u32,
    pub path: &'static [(Pj, Ty)],
    pub by: By,
    pub ty: Ty,
    how_the_body_uses_it: By,
    span: Span,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    Ref,
    Mut,
    Value,
}

type IsDropped = bool;
struct Scope {
    ends: Vec<(Loc, IsDropped)>,
}
struct Exit {
    id: u32,
    depth: usize,
    to: Place,
    out: Blk,
    again: Option<Blk>,
}
struct Env<'a> {
    checked: &'a Checked<'a>,
    captures: Vec<Vec<Capture>>,
    keeps_what_it_refers_to: bool,
}
struct Build<'a> {
    env: &'a Env<'a>,
    cx: &'a mut Infer,
    this_closure_or_0: u32,
    vars: Vec<Var>,
    blocks: Vec<Block>,
    at: Blk,
    scopes: Vec<Scope>,
    var_scope: usize,
    temp_scope: usize,
    exits: Vec<Exit>,
    var_of_local: Vec<Option<Loc>>,
    lent_to_the_guard: Vec<(u32, Place)>,
    temps_as_long_as_the_variable: Vec<E<'a>>,
    how_many_stay_forever: usize,
    outlive_the_const: Vec<Loc>,
    written_types_with_lives: Vec<(Loc, Ty)>,
    written_types_of_patterns: Vec<(Place, Ty)>,
    known: KnownOfTypes,
    ret_ty: Ty,
}

pub fn build(mut c: Checked, of: Whole) -> (Body, Vec<(u32, Body)>) {
    let mut cx = std::mem::take(&mut c.cx);
    // WHY: what a closure holds depends on what those in it hold, so they come first. It can also hold one that was made before it.
    let mut order = vec![];
    fn after(c: &Checked, around: u32, order: &mut Vec<usize>) {
        for (n, _) in c.closures.iter().enumerate().filter(|x| x.1.closure_around_or_0 == around) {
            after(c, n as u32 + 1, order);
            order.push(n);
        }
    }
    if !c.closures.is_empty() {
        after(&c, 0, &mut order);
    }
    let mut captures: Vec<Vec<Capture>> = vec![vec![]; c.closures.len()];
    for &n in &order {
        let mut t = Taker { c: &c, cx: &mut cx, this_closure_or_0: n as u32 + 1, captures_of_inner: &captures, out: vec![], known: KnownOfTypes::default() };
        t.value(c.closures[n].body);
        let moves = c.closures[n].moves;
        let mut out = t.out;
        for x in out.iter().filter(|x| moves && x.by == By::Mut) {
            let l = &c.locals[x.local as usize];
            if !l.mutable && x.path.iter().all(|p| p.0 != Pj::Deref) {
                error(x.span, format!("`{0}` can't be changed, because it isn't declared as `mut {0}`", l.name));
            }
        }
        for x in out.iter_mut().filter(|x| moves || x.by == By::Value) {
            let is_needed_whole = |i: usize| {
                let t = if i == 0 { x.ty } else { x.path[i - 1].1 };
                x.path[i].0 != Pj::Deref && !matches!(*t, Kind::Adt(a, _) if adt(a).lang.is_some_and(|l| l.str() == "manually_drop")) && has_a_drop_of_its_own(t)
            };
            let first_deref = x.path.iter().position(|p| p.0 == Pj::Deref).unwrap_or(x.path.len());
            if let Some(i) = (0..first_deref).find(|i| is_needed_whole(*i)) {
                let taken = if first_deref == 0 { x.ty } else { x.path[first_deref - 1].1 };
                if !copyable(&mut cx, &mut KnownOfTypes::default().copyable, taken) {
                    x.path = &x.path[..i];
                }
            }
        }
        settle_captures(&mut out, moves);
        let kind = out.iter().map(|c| match c.how_the_body_uses_it {
            By::Ref => FnTrait::Fn,
            By::Mut => FnTrait::FnMut,
            By::Value => FnTrait::FnOnce,
        }).max().unwrap_or(FnTrait::Fn);
        let it = closure(c.closures[n].id);
        let _ = it.kind.set(kind);
        let full = |t: Ty| cx.full(t);
        for c in &mut out {
            let t = full(c.path.last().map_or(c.ty, |p| p.1));
            // WHY: a reference that is only looked at is held itself, so that the closure can outlive the variable that it was in.
            if let (By::Ref, Kind::Ref(false, _)) = (c.by, *t) {
                c.by = By::Value;
            }
            c.ty = match c.by {
                By::Value => t,
                by => t.refer(by == By::Mut),
            };
        }
        let mut inside = vec![];
        out.iter().for_each(|c| closures_in(c.ty, &mut inside));
        if inside.contains(&c.closures[n].id) {
            error(it.at, "this closure would have itself in what it holds");
            out.clear();
        }
        let _ = it.holds.set(out.iter().map(|c| c.ty).collect());
        if let Some(s) = cx.sigs_of_open_closures.iter().find(|x| x.0 == c.closures[n].id) {
            let _ = it.sig.set((cx.full_all(s.1), cx.full(s.2)));
        }
        // WHY: these answers were found before it was known what this closure holds and how it can be called, such as whether it can be
        // copied.
        cx.forget_answers();
        captures[n] = out;
    }
    for (id, want, at) in std::mem::take(&mut cx.closures_that_have_to_be) {
        let kind = closure(id).kind.get().copied().unwrap_or(FnTrait::Fn);
        if kind > want {
            let how = match kind {
                FnTrait::FnMut => "changes something, so it can't be called from several places at once",
                _ => "gives away something that it holds, so it can only be called once",
            };
            error(if at.0 == 0 { closure(id).at } else { at }, format!("this closure {how}"));
        }
    }
    for (p, at) in cx.settle() {
        let p = match p { Pred::Trait(t, a) => Pred::Trait(t, cx.full_all(a)), p => p };
        error(at, crate::infer::show_pred(&p));
    }
    for p in std::mem::take(&mut cx.pending) {
        if let Pred::Trait(t, a) = p.pred {
            if !is_marker(t) && !failed() {
                error(p.at, format!("more has to be known of `{}` to see whether it is `{}`", cx.full(a[0]), trait_(t).name.sym));
            }
        }
    }
    if !failed() {
        for (t, at) in &c.still_unknown {
            if cx.full(*t).has(INFER) {
                error(*at, "nothing says what type this has");
            }
        }
    }
    let mut env = Env { checked: &c, captures, keeps_what_it_refers_to: false };
    let mut inner = vec![];
    for (n, cl) in c.closures.iter().enumerate() {
        let id = cl.id;
        let me = mk(Kind::Closure(id, c.generics));
        let by = *closure(id).kind.get().unwrap();
        let me = match by {
            FnTrait::FnOnce => me,
            k => me.refer(k == FnTrait::FnMut),
        };
        let tys: Vec<Ty> = std::iter::once(me).chain(cl.params.iter().map(|p| p.ty)).collect();
        let mut b = Build::new(&env, &mut cx, n as u32 + 1, cl.ret);
        // WHY: 0 is what it returns and 1 the closure itself, so its parameters start at 2.
        b.written_types_with_lives = cl.written_types_with_lives.iter().enumerate().filter_map(|(i, t)| Some((if i == 0 { 0 } else { i as Loc + 1 }, (*t)?))).collect();
        let b = b.body(&tys, &cl.params, 1, cl.body, cl.span);
        inner.push((id, b));
    }
    env.keeps_what_it_refers_to = matches!(of, Whole::ConstOrStatic(_));
    let params: Vec<Ty> = c.params.iter().map(|p| p.ty).collect();
    let mut b = Build::new(&env, &mut cx, 0, c.ret).body(&params, &c.params, 0, c.body, c.body.span);
    for (closure, local) in crate::tables::check_body(of, &b, &inner, &mut cx) {
        let of = closure.map_or(&mut b, |c| &mut inner.iter_mut().find(|i| i.0 == c).unwrap().1);
        if !of.lent_forever.contains(&local) {
            of.lent_forever.push(local);
        }
    }
    (b, inner)
}
fn build_const_without_a_name<'a>(env: &Env<'a>, cx: &mut Infer, me: u32, e: E<'a>) -> Body {
    let env = Env { checked: env.checked, captures: env.captures.clone(), keeps_what_it_refers_to: true };
    Build::new(&env, cx, me, e.ty).body(&[], &[], 0, e, e.span)
}

const LOCAL_AROUND_THE_CLOSURE: u32 = 1 << 31;

struct Taker<'a> {
    c: &'a Checked<'a>,
    cx: &'a mut Infer,
    this_closure_or_0: u32,
    captures_of_inner: &'a [Vec<Capture>],
    out: Vec<Capture>,
    known: KnownOfTypes,
}
type EndsAtAList = bool;
#[derive(Default)]
pub struct KnownOfTypes {
    copyable: Map<Ty, bool>,
    depth_looked_at_for_drop: u32,
}
fn copyable(cx: &mut Infer, memo: &mut Map<Ty, bool>, t: Ty) -> bool {
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Ref(false, _) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Never => return true,
        Kind::Ref(true, _) | Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => return false,
        Kind::Tuple([]) => return true,
        _ => {}
    }
    if let Some(b) = memo.get(&t) {
        return *b;
    }
    let b = matches!(cx.try_settled_and_undo(|cx| cx.has_for_sure(t_copy(), list(&[t]))), Has::Yes(_));
    memo.insert(t, b);
    b
}
impl<'a> Taker<'a> {
    fn is_of_this_closure_or_one_in_it(&self, local: u32) -> bool {
        let mut at = self.c.locals[local as usize].in_closure_or_0;
        while at != 0 {
            if at == self.this_closure_or_0 {
                return true;
            }
            at = self.c.closures[at as usize - 1].closure_around_or_0;
        }
        false
    }
    fn copy(&mut self, t: Ty) -> bool {
        let t = self.cx.full(t);
        copyable(self.cx, &mut self.known.copyable, t)
    }
    fn place(&mut self, e: E<'a>) -> Option<(u32, Vec<(Pj, Ty)>, EndsAtAList)> {
        match e.kind {
            EK::Local(n) => (!self.is_of_this_closure_or_one_in_it(n)).then(|| (n, vec![], false)),
            EK::Field(a, i) => {
                let mut p = self.place(a)?;
                if !p.2 {
                    p.1.push((Pj::Field(i), e.ty));
                }
                Some(p)
            }
            EK::Deref(a) if is_place(a) => {
                let mut p = self.place(a)?;
                if !p.2 {
                    p.1.push((Pj::Deref, e.ty));
                }
                Some(p)
            }
            EK::Index(a, i) => {
                self.value(i);
                let mut p = self.place(a)?;
                p.2 = true;
                Some(p)
            }
            _ => None,
        }
    }
    fn takes(&mut self, e: E<'a>, by: By) {
        if !is_place(e) {
            return self.value(e);
        }
        match e.kind {
            EK::DerefByTrait(m, a) => return self.takes(a, if m { By::Mut } else { By::Ref }),
            EK::IndexByTrait(m, a, i) => {
                self.takes(a, if m { By::Mut } else { By::Ref });
                return self.value(i);
            }
            EK::Static(_) => return,
            _ => {}
        }
        let mut root = e;
        loop {
            match root.kind {
                EK::Field(a, _) => root = a,
                EK::Index(a, i) => {
                    if !matches!(self.root(a).kind, EK::Local(n) if !self.is_of_this_closure_or_one_in_it(n)) {
                        self.value(i);
                    }
                    root = a;
                }
                EK::Deref(a) if is_place(a) => root = a,
                EK::Deref(a) => return self.value(a),
                EK::DerefByTrait(..) | EK::IndexByTrait(..) => return self.takes(root, if by == By::Ref { By::Ref } else { By::Mut }),
                _ => break,
            }
        }
        let Some((local, path, _)) = self.place(e) else {
            if !is_place(root) {
                self.value(root);
            }
            return;
        };
        self.add(local, path, by, e.span);
    }
    fn root(&self, mut e: E<'a>) -> E<'a> {
        loop {
            match e.kind {
                EK::Field(a, _) | EK::Index(a, _) | EK::Deref(a) => e = a,
                _ => return e,
            }
        }
    }
    fn add(&mut self, local: u32, path: Vec<(Pj, Ty)>, by: By, span: Span) {
        let ty = self.cx.full(self.c.locals[local as usize].ty);
        let path: Vec<(Pj, Ty)> = path.into_iter().map(|(p, t)| (p, self.cx.full(t))).collect();
        self.out.push(Capture { local, path: keep_all(path), by, ty, how_the_body_uses_it: by, span });
    }
    fn value(&mut self, e: E<'a>) {
        if is_place(e) {
            let by = if self.copy(e.ty) { By::Ref } else { By::Value };
            return self.takes(e, by);
        }
        match e.kind {
            EK::Neg(a) | EK::Not(a) | EK::Loop(_, a) | EK::LabeledBlock(_, a) | EK::Cast(a) | EK::OfWrittenType(a, _) | EK::NeverEnds(a) | EK::Unsize(a) | EK::AddressOfFn(a) | EK::Contract(_, a) | EK::Repeat(a, _) | EK::Field(a, _) => self.value(a),
            EK::Bin(op, a, b) => {
                let compares = matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge);
                if compares {
                    self.takes(a, By::Ref);
                    self.takes(b, By::Ref);
                } else {
                    self.value(a);
                    self.value(b);
                }
            }
            EK::And(a, b) | EK::Or(a, b) => {
                self.value(a);
                self.value(b);
            }
            EK::Assign(a, b) | EK::AssignOp(_, a, b) => {
                self.value(b);
                self.takes(a, By::Mut);
            }
            EK::Ref(m, a) | EK::RawRef(m, a) => self.takes(a, if m { By::Mut } else { By::Ref }),
            EK::Call(f, args) => {
                self.value(f);
                args.iter().for_each(|a| self.value(a));
            }
            EK::CallByTrait(f, args) => {
                let t = self.cx.full(f.ty);
                let by = match way_to_call_that_asks_the_least(self.cx, t) {
                    FnTrait::Fn => By::Ref,
                    FnTrait::FnMut => By::Mut,
                    FnTrait::FnOnce => By::Value,
                };
                self.takes(f, by);
                args.iter().for_each(|a| self.value(a));
            }
            EK::Tuple(l) | EK::Array(l) => l.iter().for_each(|a| self.value(a)),
            EK::Adt(_, _, l, base) => {
                l.iter().for_each(|a| self.value(a.1));
                if let Some(b) = base {
                    self.takes(b, By::Ref);
                    if !self.copy(b.ty) {
                        self.takes(b, By::Value);
                    }
                }
            }
            EK::Block(all, last) => {
                for s in all {
                    match s {
                        St::Let(p, init, els, ..) => {
                            if let Some(e) = init {
                                self.matched(e, &[*p]);
                            }
                            els.iter().for_each(|e| self.value(e));
                        }
                        St::Expr(e) => self.value(e),
                    }
                }
                last.iter().for_each(|e| self.value(e));
            }
            EK::If(c, a, b) => {
                self.value(c);
                self.value(a);
                b.iter().for_each(|e| self.value(e));
            }
            EK::Let(p, e) => self.matched(e, &[p]),
            EK::Match(e, arms) => {
                self.matched(e, &arms.iter().map(|a| a.pat).collect::<Vec<_>>());
                for a in arms {
                    a.guard.iter().for_each(|e| self.value(e));
                    self.value(a.body);
                }
            }
            EK::Break(_, a) | EK::Return(a) => a.iter().for_each(|e| self.value(e)),
            EK::Closure(n) => {
                for c in self.captures_of_inner[n as usize].clone() {
                    if !self.is_of_this_closure_or_one_in_it(c.local) {
                        let by = if c.by == By::Value && self.copy(c.ty) { By::Ref } else { c.by };
                        self.out.push(Capture { by, how_the_body_uses_it: by, ty: self.cx.full(self.c.locals[c.local as usize].ty), ..c });
                    }
                }
            }
            _ => {}
        }
    }
    // WHY: what a pattern binds is held as it's bound, what it only tests is looked at, and for `_` nothing is held.
    fn matched(&mut self, e: E<'a>, pats: &[Pt<'a>]) {
        if !is_place(e) {
            return self.value(e);
        }
        let mut any = false;
        for p in pats {
            any |= self.pattern(e, p);
        }
        if any {
            self.takes(e, By::Ref);
        }
    }
    fn pattern(&mut self, e: E<'a>, p: Pt<'a>) -> bool {
        let to = |kind, ty| -> E<'a> { self.c.nodes.keep(Ex { kind, ty, span: e.span }) };
        match p.kind {
            PK::Wild => false,
            PK::Bind { by_ref: how, sub, .. } => {
                match how {
                    Some(m) => self.takes(e, if m { By::Mut } else { By::Ref }),
                    None => self.value(e),
                }
                sub.is_some_and(|s| self.pattern(e, s))
            }
            PK::Is(_) | PK::Range { .. } | PK::FloatRange { .. } => true,
            PK::Deref(q) => self.pattern(to(EK::Deref(e), q.ty), q),
            PK::Fields(_, l) => {
                let t = self.cx.full(p.ty);
                let (whole, plain) = match *t {
                    Kind::Adt(a, _) => (adt(a).shape == Shape::Enum && adt(a).variants.len() > 1, adt(a).shape != Shape::Enum),
                    _ => (false, true),
                };
                let mut any = whole;
                for (i, q) in l {
                    let f = if plain { to(EK::Field(e, *i), q.ty) } else { e };
                    any |= if plain { self.pattern(f, q) } else { self.pattern_of_what_is_only_taken_whole(e, q) };
                }
                any
            }
            PK::Slice(a, rest, b) => {
                let mut any = true;
                for q in a.iter().chain(b).chain(rest.flatten()) {
                    any |= self.pattern_of_what_is_only_taken_whole(e, q);
                }
                any
            }
            PK::Or(l) => l.iter().fold(false, |any, q| self.pattern(e, q) | any),
        }
    }
    fn pattern_of_what_is_only_taken_whole(&mut self, e: E<'a>, p: Pt<'a>) -> bool {
        match p.kind {
            PK::Wild => false,
            PK::Bind { by_ref: how, sub, .. } => {
                match how {
                    Some(m) => self.takes(e, if m { By::Mut } else { By::Ref }),
                    None => {
                        let by = if self.copy(p.ty) { By::Ref } else { By::Value };
                        self.takes(e, by)
                    }
                }
                sub.is_some_and(|s| self.pattern_of_what_is_only_taken_whole(e, s))
            }
            PK::Deref(q) => self.pattern_of_what_is_only_taken_whole(e, q),
            PK::Fields(_, l) => l.iter().fold(true, |any, q| self.pattern_of_what_is_only_taken_whole(e, q.1) | any),
            PK::Slice(a, rest, b) => a.iter().chain(b).chain(rest.flatten()).fold(true, |any, q| self.pattern_of_what_is_only_taken_whole(e, q) | any),
            PK::Or(l) => l.iter().fold(true, |any, q| self.pattern_of_what_is_only_taken_whole(e, q) | any),
            _ => true,
        }
    }
}
fn way_to_call_that_asks_the_least(cx: &mut Infer, t: Ty) -> FnTrait {
    match *t {
        Kind::Closure(c, _) => return closure(c).kind.get().copied().unwrap_or(FnTrait::Fn),
        Kind::Ref(false, _) => return FnTrait::Fn,
        Kind::Ref(true, u) => return way_to_call_that_asks_the_least(cx, cx.full(u)).min(FnTrait::FnMut),
        _ => {}
    }
    let env = cx.env.clone();
    let named = |tr: u32| env.iter().any(|p| matches!(p, Pred::Trait(u, a) if *u == tr && a[0] == t));
    if named(t_fn()) {
        return FnTrait::Fn;
    }
    if named(t_fn_mut()) {
        return FnTrait::FnMut;
    }
    if let Kind::Dyn(b) = *t {
        let has = |tr| b.iter().any(|b| b.of == tr);
        return if has(t_fn()) { FnTrait::Fn } else if has(t_fn_mut()) { FnTrait::FnMut } else { FnTrait::FnOnce };
    }
    for (tr, k) in [(t_fn(), FnTrait::Fn), (t_fn_mut(), FnTrait::FnMut)] {
        let args = cx.fresh();
        if matches!(cx.has(tr, list(&[t, args])), Has::Yes(From::Given(_) | From::Impl(..) | From::Call { .. })) {
            return k;
        }
    }
    FnTrait::FnOnce
}
fn settle_captures(all: &mut Vec<Capture>, moves: bool) {
    for c in all.iter_mut() {
        let ty_at = |i: usize| if i == 0 { c.ty } else { c.path[i - 1].1 };
        let derefs = c.path.iter().position(|p| p.0 == Pj::Deref);
        // WHY: whatever the body does behind a `&T` or a raw pointer, the reference that the closure holds stays as it is, so the closure
        // can still be an `Fn`.
        let through_shared = (0..c.path.len()).any(|i| c.path[i].0 == Pj::Deref && matches!(*ty_at(i), Kind::Ref(false, _) | Kind::Ptr(..)));
        if through_shared && c.how_the_body_uses_it > By::Ref {
            c.how_the_body_uses_it = By::Ref;
            if c.by == By::Mut {
                c.by = By::Ref;
            }
        }
        let mut cut = c.path.len();
        if moves || c.by == By::Value {
            cut = derefs.unwrap_or(cut);
            c.by = By::Value;
        }
        for (i, p) in c.path.iter().enumerate() {
            let t = ty_at(i);
            let stop = match (*t, p.0) {
                (Kind::Ptr(..), Pj::Deref) => true,
                (Kind::Adt(a, _), Pj::Field(_)) => adt(a).shape == Shape::Union || adt(a).repr.packed,
                _ => false,
            };
            if stop {
                cut = cut.min(i);
                break;
            }
        }
        c.path = &c.path[..cut];
    }
    let mut out: Vec<Capture> = vec![];
    for c in all.drain(..) {
        let starts = |a: &Capture, b: &Capture| a.local == b.local && a.path.len() <= b.path.len() && a.path.iter().zip(b.path).all(|(x, y)| x.0 == y.0);
        if let Some(o) = out.iter_mut().find(|o| starts(o, &c)) {
            o.by = o.by.max(c.by);
            o.how_the_body_uses_it = o.how_the_body_uses_it.max(c.how_the_body_uses_it);
        } else {
            let mut c = c;
            out.retain(|o| {
                let inside = starts(&c, o);
                if inside {
                    c.by = c.by.max(o.by);
                    c.how_the_body_uses_it = c.how_the_body_uses_it.max(o.how_the_body_uses_it);
                }
                !inside
            });
            out.push(c);
        }
    }
    // WHY: two that became one can now be taken whole from behind a reference, and that has to end at the reference once more.
    if out.iter().any(|c| c.by == By::Value && c.path.iter().any(|p| p.0 == Pj::Deref)) {
        settle_captures(&mut out, moves);
    }
    *all = out;
}

pub fn is_place(e: E) -> bool {
    matches!(e.kind, EK::Local(_) | EK::Static(_) | EK::Deref(_) | EK::DerefByTrait(..) | EK::Index(..) | EK::IndexByTrait(..)) || matches!(e.kind, EK::Field(a, _) if is_place(a))
}
fn only_looks_up(e: E) -> bool {
    match e.kind {
        EK::IntCharOrBool(_) | EK::Float(_) | EK::Str(_) | EK::Bytes(_) | EK::Local(_) | EK::Static(_) | EK::Const(..) | EK::ConstParam(_) | EK::Fn(_) => true,
        EK::Neg(a) | EK::Not(a) | EK::Ref(_, a) | EK::RawRef(_, a) | EK::Deref(a) | EK::Field(a, _) | EK::Cast(a) | EK::OfWrittenType(a, _) | EK::Unsize(a) => only_looks_up(a),
        EK::Bin(_, a, b) | EK::Index(a, b) => only_looks_up(a) && only_looks_up(b),
        EK::Tuple(l) => l.iter().all(|a| only_looks_up(a)),
        _ => false,
    }
}
pub fn is_plain(t: Ty) -> bool {
    matches!(*t, Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Ptr(..) | Kind::Fn(..))
}
fn closures_in(t: Ty, out: &mut Vec<u32>) {
    t.walk(&mut |t| if let Kind::Closure(c, _) = *t {
        if !out.contains(&c) {
            out.push(c);
            closure(c).holds.get().into_iter().flatten().for_each(|t| closures_in(*t, out));
        }
    });
}
pub fn no_end_is_noted_for(t: Ty) -> bool {
    t.is_unit() || t.is_never()
}
const DEEPEST_LOOKED_AT_BEFORE_IT_MAY_DROP: u32 = 200;
pub fn may_drop(cx: &mut Infer, known: &mut KnownOfTypes, t: Ty) -> bool {
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Error | Kind::Const(_) | Kind::Infer(_) | Kind::At(_) | Kind::In(..) => false,
        Kind::Dyn(_) => true,
        Kind::Slice(e) | Kind::Array(e, _) => may_drop(cx, known, e),
        Kind::Tuple(l) => l.iter().any(|t| may_drop(cx, known, *t)),
        Kind::Closure(c, args) => closure(c).holds.get().is_none_or(|h| h.iter().any(|t| may_drop(cx, known, t.subst(args)))),
        Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) => !copyable(cx, &mut known.copyable, t),
        Kind::Adt(a, args) => {
            let it = adt(a);
            match it.lang.map_or("", |l| l.str()) {
                "manually_drop" => return false,
                "box" => return true,
                _ => {}
            }
            if it.shape == Shape::Union {
                return false;
            }
            // WHY: one that has itself in it is only refused once all types are known, and until then this has to end.
            if known.depth_looked_at_for_drop == DEEPEST_LOOKED_AT_BEFORE_IT_MAY_DROP {
                return true;
            }
            known.depth_looked_at_for_drop += 1;
            let b = impls_for(t_drop(), head_of(t)).next().is_some() || field_types(a).iter().flatten().any(|f| {
                let f = f.subst(args);
                let f = if f.has(PROJ) { cx.normal(f, Span(0)) } else { f };
                may_drop(cx, known, f)
            });
            known.depth_looked_at_for_drop -= 1;
            b
        }
    }
}

#[derive(Clone)]
struct Case<'a> {
    tests: Vec<(Place, Pt<'a>)>,
    binds: Vec<(u32, Option<bool>, Place, Span)>,
    arm: usize,
}
type NumbersLeft = Vec<(i128, i128)>;
struct Known {
    place: Place,
    of_how_many: bool,
    // WHY: empty means that it's no number, and not that nothing is left.
    can_still_be: NumbersLeft,
}
struct Tree<'a> {
    arms_that_are_reached: Vec<Option<Blk>>,
    guards: Vec<Option<E<'a>>>,
    if_nothing_fits: Option<Blk>,
    hidden: bool,
    span: Span,
    seen: usize,
    known: Vec<Known>,
}
enum Test<'a> {
    Variant(u32),
    Range { of_how_many: bool, from: i128, to: i128 },
    EqualsConst(E<'a>),
    Float(Option<f64>, Option<f64>, bool),
}

impl<'a> Build<'a> {
    fn new(env: &'a Env, cx: &'a mut Infer, me: u32, ret: Ty) -> Build<'a> {
        let ret_ty = cx.full(ret);
        Build {
            env, cx, this_closure_or_0: me, ret_ty,
            vars: vec![], blocks: vec![], at: 0, scopes: vec![], var_scope: 0, temp_scope: 0, exits: vec![],
            var_of_local: vec![None; env.checked.locals.len()], temps_as_long_as_the_variable: vec![], how_many_stay_forever: 0, outlive_the_const: vec![], written_types_with_lives: vec![], written_types_of_patterns: vec![], known: KnownOfTypes::default(), lent_to_the_guard: vec![],
        }
    }
    fn body(mut self, params: &[Ty], pats: &[Pt<'a>], skip: usize, e: E<'a>, span: Span) -> Body {
        let ret = self.ret_ty;
        self.local(ret, span);
        self.block();
        self.scopes.push(Scope { ends: vec![] });
        for t in params {
            let t = self.ty(*t);
            let l = self.local(t, span);
            self.ends(0, l);
        }
        for (i, p) in pats.iter().enumerate() {
            let l = (i + 1 + skip) as Loc;
            if let PK::Bind { local: n, by_ref: None, sub: None } = p.kind {
                let it = &self.env.checked.locals[n as usize];
                self.vars[l as usize].name = Some(it.name);
                self.vars[l as usize].mutable = it.mutable;
                self.vars[l as usize].span = it.span;
                self.var_of_local[n as usize] = Some(l);
            } else {
                self.vars[l as usize].mutable = true;
                self.bind(Place::of(l), p, None);
            }
        }
        // WHY: in Rust, what the last expression works with is dropped before the parameters are.
        self.scopes.push(Scope { ends: vec![] });
        (self.var_scope, self.temp_scope) = (1, 1);
        if self.env.keeps_what_it_refers_to {
            self.extend(e, false);
            self.how_many_stay_forever = self.temps_as_long_as_the_variable.len();
        }
        self.fill_empty(Place::of(Body::RETURNED), e);
        self.pop();
        self.pop();
        self.end(End::Return);
        let mut b = Body { vars: self.vars, params: params.len(), blocks: self.blocks, outlive_the_const: self.outlive_the_const, lent_forever: vec![], written_types_with_lives: self.written_types_with_lives, written_types_of_patterns: self.written_types_of_patterns, span };
        leave_out_unreached_and_join_blocks(&mut b);
        crate::own::check_moves_and_settle_drops(&mut b, self.cx);
        b
    }

    fn ty(&mut self, t: Ty) -> Ty {
        if !t.has(INFER) {
            return t;
        }
        let u = self.cx.full(t);
        u.walk(&mut |t| {
            if let Kind::Array(_, n) = *t {
                if n.has(INFER) && !failed() {
                    error(self.env.checked.body.span, "nothing says how long an array in here is");
                }
            }
        });
        // WHY: what is still unknown never gets a value, so any type will do.
        if u.has(INFER) { u.fold(&mut |t| if let Kind::Infer(_) = *t { Some(Ty::unit()) } else { None }) } else { u }
    }
    fn local(&mut self, ty: Ty, span: Span) -> Loc {
        self.vars.push(Var { ty, name: None, mutable: true, span });
        self.vars.len() as Loc - 1
    }
    // WHY: it's dropped before what it was made with, so it's only added to what has to be dropped once that is in there.
    fn temp(&mut self, e: E<'a>, ty: Ty) -> Loc {
        let l = self.local(ty, e.span);
        self.fill_empty(Place::of(l), e);
        let long = self.temps_as_long_as_the_variable.iter().position(|x| std::ptr::eq(*x, e));
        if long.is_some_and(|n| n < self.how_many_stay_forever) {
            if self.has_something_that_can_change_while_shared(e) {
                error(e.span, "a constant can't refer to something that can change");
            }
            self.outlive_the_const.push(l);
            return l;
        }
        let s = if long.is_some() { self.var_scope } else { self.temp_scope };
        self.ends(s, l);
        l
    }
    fn ends(&mut self, scope: usize, l: Loc) {
        let t = self.vars[l as usize].ty;
        if no_end_is_noted_for(t) {
            return;
        }
        let drops = may_drop(self.cx, &mut self.known, t);
        self.scopes[scope].ends.push((l, drops));
    }
    fn block(&mut self) -> Blk {
        self.blocks.push(Block { steps: vec![], end: End::Never, span: Span(0) });
        self.blocks.len() as Blk - 1
    }
    fn step(&mut self, s: Step, span: Span) {
        self.blocks[self.at as usize].steps.push((s, span));
    }
    fn set(&mut self, p: Place, v: Rv, span: Span) {
        self.step(Step::Set(p, v), span);
    }
    fn end(&mut self, e: End) {
        self.blocks[self.at as usize].end = e;
    }
    fn goto(&mut self, b: Blk) {
        self.end(End::Goto(b));
    }
    fn go_on_where_nothing_gets(&mut self) {
        self.at = self.block();
    }
    fn copies(&mut self, t: Ty) -> bool {
        copyable(self.cx, &mut self.known.copyable, t)
    }
    fn take(&mut self, p: Place, t: Ty) -> Val {
        if self.copies(t) { Val::Copy(p) } else { Val::Move(p) }
    }
    fn finish(&mut self, ends: Vec<(Loc, IsDropped)>, span: Span) {
        for (l, drops) in ends.into_iter().rev() {
            if drops {
                self.step(Step::Drop(Place::of(l)), span);
            }
            self.step(Step::Dead(l), span);
        }
    }
    fn pop(&mut self) {
        let s = self.scopes.pop().unwrap();
        self.finish(s.ends, Span(0));
    }
    fn end_all_down_to(&mut self, depth: usize, span: Span) {
        for i in (depth..self.scopes.len()).rev() {
            let ends = self.scopes[i].ends.clone();
            self.finish(ends, span);
        }
    }
    fn with_temps_of_its_own<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (v, t) = (self.var_scope, self.temp_scope);
        self.scopes.push(Scope { ends: vec![] });
        self.temp_scope = self.scopes.len() - 1;
        self.var_scope = self.temp_scope;
        let r = f(self);
        self.pop();
        (self.var_scope, self.temp_scope) = (v, t);
        r
    }

    fn place(&mut self, e: E<'a>) -> Place {
        let p = self.raw_place(e);
        self.as_held_by_this_closure(p)
    }
    fn as_held_by_this_closure(&mut self, p: Place) -> Place {
        if p.local & LOCAL_AROUND_THE_CLOSURE == 0 {
            return p;
        }
        let n = p.local & !LOCAL_AROUND_THE_CLOSURE;
        let me = self.this_closure_or_0 as usize - 1;
        let all = &self.env.captures[me];
        let at = all.iter().position(|c| c.local == n && c.path.len() <= p.path.len() && c.path.iter().zip(p.path).all(|(a, b)| a.0 == b.0));
        let Some(at) = at else {
            // WHY: the closure only holds parts of it. A pattern asks for the whole first, and goes on to one of the parts.
            if all.iter().any(|c| c.local == n && c.path.len() > p.path.len() && c.path.iter().zip(p.path).all(|(a, b)| a.0 == b.0)) {
                return p;
            }
            // WHY: the closure doesn't hold it, because the body names it without using it, as in `let _ = x`.
            let t = self.ty(self.env.checked.locals[n as usize].ty);
            let l = self.local(t, Span(0));
            return Place { local: l, path: p.path };
        };
        let c = all[at];
        let mut out = Place::of(1);
        if let Kind::Ref(_, t) = *self.vars[1].ty {
            out = out.deref(t);
        }
        out = out.field(at as u32, c.ty);
        if let (By::Ref | By::Mut, Kind::Ref(_, t)) = (c.by, *c.ty) {
            out = out.deref(t);
        }
        for (pj, t) in &p.path[c.path.len()..] {
            out = out.to(*pj, *t);
        }
        out
    }
    fn raw_place(&mut self, e: E<'a>) -> Place {
        let ty = self.ty(e.ty);
        match e.kind {
            EK::Local(n) => {
                if let Some((_, p)) = self.lent_to_the_guard.iter().rev().find(|x| x.0 == n) {
                    return *p;
                }
                if let Some(l) = self.var_of_local[n as usize] {
                    return Place::of(l);
                }
                if self.env.checked.locals[n as usize].in_closure_or_0 == self.this_closure_or_0 {
                    // WHY: it's declared before it's used, except in code that nothing gets to.
                    return Place::of(self.declare(n));
                }
                Place { local: n | LOCAL_AROUND_THE_CLOSURE, path: &[] }
            }
            EK::Static(c) => {
                let p = ty.ptr(konst(c).ast.mutable);
                let l = self.local(p, e.span);
                self.set(Place::of(l), Rv::Use(Val::Con(Con::AddressOfStatic(c), p)), e.span);
                Place::of(l).deref(ty)
            }
            EK::Field(a, i) => self.raw_place(a).field(i, ty),
            EK::Deref(a) => {
                if is_place(a) { self.raw_place(a).deref(ty) } else { self.place_or_temp(a).deref(ty) }
            }
            EK::DerefByTrait(m, a) => {
                let t = self.ty(a.ty);
                let r = self.lend_as_an_argument(m, a);
                let l = self.local(ty.refer(m), e.span);
                let tr = if m { t_deref_mut() } else { t_deref() };
                self.step(Step::Call(Place::of(l), Callee::Fn(trait_(tr).fns[0].1, list(&[t]), None), keep_all(vec![r])), e.span);
                Place::of(l).deref(ty)
            }
            EK::Index(a, i) => {
                let of = self.place(a);
                let i = self.index_that_nothing_changes(i);
                self.step(Step::CheckIndex { index: i, list: of }, e.span);
                of.to(Pj::CheckedIndex(i), ty)
            }
            EK::IndexByTrait(m, a, i) => {
                let (t, u) = (self.ty(a.ty), self.ty(i.ty));
                let r = self.lend_as_an_argument(m, a);
                let i = self.value(i);
                let l = self.local(ty.refer(m), e.span);
                let tr = if m { t_index_mut() } else { t_index() };
                self.step(Step::Call(Place::of(l), Callee::Fn(trait_(tr).fns[0].1, list(&[t, u]), None), keep_all(vec![r, i])), e.span);
                Place::of(l).deref(ty)
            }
            _ => self.place_or_temp(e),
        }
    }
    fn index_that_nothing_changes(&mut self, i: E<'a>) -> Loc {
        let v = self.value(i);
        let l = self.local(Ty::usize(), i.span);
        self.set(Place::of(l), Rv::Use(v), i.span);
        l
    }
    fn place_or_temp(&mut self, e: E<'a>) -> Place {
        if is_place(e) {
            return self.place(e);
        }
        let ty = self.ty(e.ty);
        Place::of(self.temp(e, ty))
    }
    fn lend_as_an_argument(&mut self, m: bool, e: E<'a>) -> Val {
        let ty = self.ty(e.ty);
        let p = self.place_or_temp(e);
        let l = self.local(ty.refer(m), e.span);
        self.set(Place::of(l), Rv::Ref(m, p), e.span);
        Val::Move(Place::of(l))
    }

    fn con(&mut self, e: E<'a>) -> Option<Con> {
        Some(match e.kind {
            EK::IntCharOrBool(v) => Con::int(v),
            EK::Float(v) => Con::Float(v),
            EK::Str(s) => Con::Str(s),
            EK::Bytes(s) => Con::Bytes(s),
            EK::Const(c, args, said) => Con::NamedConst(c, keep((list(&args.iter().map(|t| self.ty(*t)).collect::<Vec<_>>()), said))),
            EK::ConstParam(t) => Con::ConstParam(t),
            EK::Fn(Some(said)) => Con::FnWithWritten(said),
            EK::Fn(None) | EK::Tuple([]) => Con::AllInItsType,
            _ => return None,
        })
    }
    fn value(&mut self, e: E<'a>) -> Val {
        let ty = self.ty(e.ty);
        if let Some(c) = self.con(e) {
            return Val::Con(c, ty);
        }
        if is_place(e) || matches!(e.kind, EK::Field(..)) {
            let p = self.place(e);
            return self.take(p, ty);
        }
        let l = self.local(ty, e.span);
        self.fill_empty(Place::of(l), e);
        self.take(Place::of(l), ty)
    }
    // WHY: what comes later can change what the earlier ones were made from, or leave before all of them are used.
    fn values(&mut self, all: &[E<'a>]) -> Vec<Val> {
        let mut out = vec![];
        let calm = all.iter().rposition(|e| !only_looks_up(e)).unwrap_or(0);
        for (i, e) in all.iter().enumerate() {
            let v = self.value(e);
            // WHY: what was found by calling something may be borrowed from what the call is about to change. And what is read through a
            // reference is read before what comes earlier is there to be changed.
            let through = matches!(v, Val::Copy(p) if p.path.iter().any(|x| x.0 == Pj::Deref)) && all[..i].iter().any(|e| matches!(*self.ty(e.ty), Kind::Ref(true, _)));
            out.push(if i < calm || !only_looks_up(e) || through { self.kept(v, e) } else { v });
        }
        out
    }
    fn kept(&mut self, v: Val, e: E<'a>) -> Val {
        let (Val::Copy(p) | Val::Move(p)) = v else { return v };
        let ty = self.ty(e.ty);
        let own = p.path.is_empty() && self.vars[p.local as usize].name.is_none() && p.local as usize > 0 && !is_place(e);
        let drops = may_drop(self.cx, &mut self.known, ty);
        if own {
            if drops {
                self.ends(self.temp_scope, p.local);
            }
            return v;
        }
        let l = self.local(ty, e.span);
        self.set(Place::of(l), Rv::Use(v), e.span);
        if drops {
            self.ends(self.temp_scope, l);
        }
        self.take(Place::of(l), ty)
    }
    fn call(&mut self, to: Place, f: Callee, args: Vec<Val>, span: Span) {
        self.step(Step::Call(to, f, keep_all(args)), span);
        if self.place_ty(to).is_never() {
            self.end(End::Never);
            self.go_on_where_nothing_gets();
        }
    }
    fn place_ty(&self, p: Place) -> Ty {
        p.path.last().map_or(self.vars[p.local as usize].ty, |l| l.1)
    }
    fn run_for_its_effects(&mut self, e: E<'a>) {
        match e.kind {
            // WHY: `let _ = x` neither reads nor moves `x`.
            _ if is_place(e) => {
                self.place(e);
            }
            EK::Assign(..) | EK::AssignOp(..) | EK::Block(..) | EK::If(..) | EK::Loop(..) | EK::Match(..) | EK::LabeledBlock(..) | EK::Return(_) | EK::Break(..) | EK::Continue(_) => {
                let t = self.ty(e.ty);
                self.temp(e, t);
            }
            _ => {
                self.place_or_temp(e);
            }
        }
    }
    fn fill_empty(&mut self, to: Place, e: E<'a>) {
        let at = e.span;
        let ty = self.ty(e.ty);
        if let Some(c) = self.con(e) {
            return self.set(to, Rv::Use(Val::Con(c, ty)), at);
        }
        if is_place(e) || matches!(e.kind, EK::Field(..)) {
            let p = self.place(e);
            let v = self.take(p, ty);
            return self.set(to, Rv::Use(v), at);
        }
        match e.kind {
            EK::Neg(a) | EK::Not(a) => {
                let t = self.ty(a.ty);
                let v = self.value(a);
                let neg = matches!(e.kind, EK::Neg(_));
                if is_plain(t) {
                    self.set(to, if neg { Rv::Neg(v, t) } else { Rv::Not(v, t) }, at);
                } else {
                    let tr = if neg { t_neg() } else { t_not() };
                    self.call(to, Callee::Fn(trait_(tr).fns[0].1, list(&[t]), None), vec![v], at);
                }
            }
            EK::Bin(op, a, b) => {
                let (t, u) = (self.ty(a.ty), self.ty(b.ty));
                if is_plain(t) && is_plain(u) || t.is_unit() || t.is_never() {
                    let v = self.values(&[a, b]);
                    return self.set(to, Rv::Bin(op, keep([v[0], v[1]]), t, u), at);
                }
                let f = Callee::Fn(method_of_operator(op), list(&[t, u]), None);
                if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                    let x = self.lend_as_an_argument(false, a);
                    let y = self.lend_as_an_argument(false, b);
                    return self.call(to, f, vec![x, y], at);
                }
                let v = self.values(&[a, b]);
                self.call(to, f, v, at);
            }
            EK::And(..) | EK::Or(..) => {
                let (yes, no, on) = (self.block(), self.block(), self.block());
                self.cond(e, yes, no);
                for (b, v) in [(yes, 1), (no, 0)] {
                    self.at = b;
                    self.set(to, Rv::Use(Val::Con(Con::int(v), Ty::bool())), at);
                    self.goto(on);
                }
                self.at = on;
            }
            EK::Assign(a, b) => {
                let v = self.value(b);
                let v = if only_looks_up(a) && only_looks_up(b) { v } else { self.kept(v, b) };
                let p = self.place(a);
                let t = self.ty(a.ty);
                if may_drop(self.cx, &mut self.known, t) {
                    // WHY: the new value can be a part of the old one, so it's put aside before that is dropped.
                    let v = self.kept_apart(v, t, at);
                    self.step(Step::Drop(p), at);
                    self.set(p, Rv::Use(v), at);
                } else {
                    self.set(p, Rv::Use(v), at);
                }
                self.unit(to, at);
            }
            EK::AssignOp(op, a, b) => {
                let (t, u) = (self.ty(a.ty), self.ty(b.ty));
                if is_plain(t) && is_plain(u) {
                    let v = self.value(b);
                    let v = if only_looks_up(a) && only_looks_up(b) { v } else { self.kept(v, b) };
                    let p = self.place(a);
                    self.set(p, Rv::Bin(op, keep([Val::Copy(p), v]), t, u), at);
                } else {
                    let x = self.lend_as_an_argument(true, a);
                    let y = self.value(b);
                    let l = self.local(Ty::unit(), at);
                    self.call(Place::of(l), Callee::Fn(trait_(op_trait(op, true)).fns[0].1, list(&[t, u]), None), vec![x, y], at);
                }
                self.unit(to, at);
            }
            EK::Ref(m, a) => {
                if (!m || matches!(a.kind, EK::Array([]))) && !is_place(a) && self.keeps(a) {
                    let body = build_const_without_a_name(self.env, self.cx, self.this_closure_or_0, a);
                    return self.set(to, Rv::Use(Val::Con(Con::AddressOfUnnamedConst(keep(body)), ty)), at);
                }
                let p = self.place_or_temp(a);
                self.set(to, Rv::Ref(m, p), at);
            }
            EK::RawRef(m, a) => {
                let p = self.place_or_temp(a);
                self.set(to, Rv::Raw(m, p), at);
            }
            EK::Call(f, args) => {
                let t = self.ty(f.ty);
                match *t {
                    Kind::FnDef(n, targs) => {
                        let said = if let EK::Fn(said) = f.kind { said } else {
                            self.run_for_its_effects(f);
                            None
                        };
                        let v = self.values(args);
                        match as_ctor(n) {
                            Some((a, i)) => self.set(to, Rv::Agg(Agg::Adt(a, i), ty, keep_all(v)), at),
                            None => self.call(to, Callee::Fn(n, targs, said), v, at),
                        }
                    }
                    _ => {
                        let g = self.value(f);
                        let g = if args.iter().all(|a| only_looks_up(a)) { g } else { self.kept(g, f) };
                        let v = self.values(args);
                        self.call(to, Callee::Ptr(g, t), v, at);
                    }
                }
            }
            EK::CallByTrait(f, args) => {
                let t = self.ty(f.ty);
                // WHY: to call `f`, which is a `&mut F`, lends what it leads to and doesn't give `f` away.
                let (by, x) = match *t {
                    Kind::Ref(m, u) => {
                        let u = self.ty(u);
                        let k = way_to_call_that_asks_the_least(self.cx, u).min(if m { FnTrait::FnMut } else { FnTrait::Fn });
                        let p = self.place_or_temp(f).deref(u);
                        let l = self.local(u.refer(k == FnTrait::FnMut), at);
                        self.set(Place::of(l), Rv::Ref(k == FnTrait::FnMut, p), at);
                        (Callee::ByTraitOfFirstArg(k, u), Val::Move(Place::of(l)))
                    }
                    _ => match way_to_call_that_asks_the_least(self.cx, t) {
                        FnTrait::FnOnce => {
                            let now = args.iter().all(|a| only_looks_up(a));
                            let v = match (&*t, &f.kind) {
                                // WHY: a value without a known size can't be put aside, but its box can.
                                (Kind::Dyn(_), EK::Deref(b)) if !now => {
                                    let v = self.value(b);
                                    match self.kept(v, b) {
                                        Val::Copy(p) | Val::Move(p) => Val::Move(p.deref(t)),
                                        v => v,
                                    }
                                }
                                _ => {
                                    let v = self.value(f);
                                    if now { v } else { self.kept(v, f) }
                                }
                            };
                            (Callee::ByTraitOfFirstArg(FnTrait::FnOnce, t), v)
                        }
                        k => (Callee::ByTraitOfFirstArg(k, t), self.lend_as_an_argument(k == FnTrait::FnMut, f)),
                    },
                };
                let mut v = vec![x];
                v.extend(self.values(args));
                self.call(to, by, v, at);
            }
            EK::Tuple(l) | EK::Array(l) => {
                let v = self.values(l);
                let kind = if matches!(e.kind, EK::Tuple(_)) { Agg::Tuple } else { Agg::Array };
                self.set(to, Rv::Agg(kind, ty, keep_all(v)), at);
            }
            EK::Repeat(a, _) => {
                let v = self.value(a);
                self.set(to, Rv::Repeat(v, ty), at);
            }
            EK::Adt(a, i, fields, base) => {
                let es: Vec<E<'a>> = fields.iter().map(|f| f.1).collect();
                let v = self.values(&es);
                let Kind::Adt(_, args) = *ty else { return };
                if adt(a).shape == Shape::Union {
                    let (n, t) = (fields[0].0, self.ty(fields[0].1.ty));
                    return self.set(to.field(n, t), Rv::Use(v[0]), at);
                }
                let tys = &field_types(a)[i as usize];
                let base = base.map(|b| self.place_or_temp(b));
                let mut all = vec![];
                for (n, t) in tys.iter().enumerate() {
                    match fields.iter().position(|f| f.0 == n as u32) {
                        Some(k) => all.push(v[k]),
                        None => {
                            let t = self.cx.normal(t.subst(args), at);
                            let t = self.ty(t);
                            let Some(b) = base else { return };
                            let v = self.take(b.field(n as u32, t), t);
                            all.push(v);
                        }
                    }
                }
                self.set(to, Rv::Agg(Agg::Adt(a, i), ty, keep_all(all)), at);
            }
            EK::Block(all, last) => self.scoped(all, last, to, at),
            EK::If(c, a, b) => {
                let (yes, no, on) = (self.block(), self.block(), self.block());
                let vars = std::mem::replace(&mut self.var_scope, self.scopes.len());
                self.scopes.push(Scope { ends: vec![] });
                let depth = self.scopes.len();
                    self.cond(c, yes, no);
                // WHY: in `if let A = a && let B = b`, what the first one bound has to be dropped here too if the second one fails.
                let ends = self.scopes[depth - 1].ends.clone();
                self.at = no;
                self.finish(ends, at);
                let else_ = self.at;
                self.at = yes;
                self.with_temps_of_its_own(|s| s.fill_empty(to, a));
                self.pop();
                debug_assert_eq!(self.scopes.len(), depth - 1);
                self.goto(on);
                self.var_scope = vars;
                self.at = else_;
                match b {
                    Some(b) => self.with_temps_of_its_own(|s| s.fill_empty(to, b)),
                    None => self.unit(to, at),
                }
                self.goto(on);
                self.at = on;
            }
            EK::Let(..) => {
                let (yes, no, on) = (self.block(), self.block(), self.block());
                self.cond(e, yes, no);
                for (b, v) in [(yes, 1), (no, 0)] {
                    self.at = b;
                    self.set(to, Rv::Use(Val::Con(Con::int(v), Ty::bool())), at);
                    self.goto(on);
                }
                self.at = on;
            }
            EK::Match(x, arms) => self.matching(to, x, arms, at),
            EK::Loop(id, a) => {
                let (again, out) = (self.block(), self.block());
                self.goto(again);
                self.at = again;
                self.exits.push(Exit { id, depth: self.scopes.len(), to, out, again: Some(again) });
                let l = self.local(Ty::unit(), at);
                self.with_temps_of_its_own(|s| s.fill_empty(Place::of(l), a));
                self.goto(again);
                self.exits.pop();
                self.at = out;
            }
            EK::LabeledBlock(id, a) => {
                let out = self.block();
                self.exits.push(Exit { id, depth: self.scopes.len(), to, out, again: None });
                self.with_temps_of_its_own(|s| s.fill_empty(to, a));
                self.goto(out);
                self.exits.pop();
                self.at = out;
            }
            EK::Break(id, v) => {
                let Some(x) = self.exits.iter().rfind(|x| x.id == id) else { return };
                let (depth, dest, out) = (x.depth, x.to, x.out);
                match v {
                    Some(v) => self.fill_empty(dest, v),
                    None => self.unit(dest, at),
                }
                self.end_all_down_to(depth, at);
                self.goto(out);
                self.go_on_where_nothing_gets();
            }
            EK::Continue(id) => {
                let Some(x) = self.exits.iter().rfind(|x| x.id == id) else { return };
                let (depth, again) = (x.depth, x.again.unwrap());
                self.end_all_down_to(depth, at);
                self.goto(again);
                self.go_on_where_nothing_gets();
            }
            EK::Return(v) => {
                match v {
                    Some(v) => self.fill_empty(Place::of(Body::RETURNED), v),
                    None => self.unit(Place::of(Body::RETURNED), at),
                }
                self.end_all_down_to(0, at);
                self.end(End::Return);
                self.go_on_where_nothing_gets();
            }
            EK::Closure(n) => {
                let mut v = vec![];
                for c in self.env.captures[n as usize].clone() {
                    let own = self.var_of_local[c.local as usize];
                    let from = match own {
                        _ if self.lent_to_the_guard.iter().any(|x| x.0 == c.local) => {
                            let p = self.lent_to_the_guard.iter().rev().find(|x| x.0 == c.local).unwrap().1;
                            Place { local: p.local, path: keep_all([p.path, c.path].concat()) }
                        }
                        Some(l) => Place { local: l, path: c.path },
                        None if self.env.checked.locals[c.local as usize].in_closure_or_0 == self.this_closure_or_0 => Place { local: self.declare(c.local), path: c.path },
                        None => self.as_held_by_this_closure(Place { local: c.local | LOCAL_AROUND_THE_CLOSURE, path: c.path }),
                    };
                    if c.by == By::Value {
                        v.push(self.take(from, c.ty));
                    } else {
                        let l = self.local(c.ty, c.span);
                        self.set(Place::of(l), Rv::Ref(c.by == By::Mut, from), c.span);
                        v.push(Val::Move(Place::of(l)));
                    }
                }
                let id = self.env.checked.closures[n as usize].id;
                self.set(to, Rv::Agg(Agg::Closure(id), ty, keep_all(v)), at);
            }
            EK::Cast(a) if self.ty(a.ty) == ty && !matches!(*ty, Kind::Ptr(..)) => self.fill_empty(to, a),
            EK::Cast(a) if self.ty(a.ty).is_never() => {
                let l = self.local(Ty::never(), at);
                self.fill_empty(Place::of(l), a);
                self.end(End::Never);
                self.go_on_where_nothing_gets();
            }
            EK::Cast(a) => {
                let t = self.ty(a.ty);
                let v = self.value(a);
                self.set(to, Rv::Cast(v, t, ty), at);
            }
            EK::OfWrittenType(a, said) => {
                let l = self.local(ty, at);
                self.written_types_with_lives.push((l, said));
                self.fill_empty(Place::of(l), a);
                let v = self.take(Place::of(l), ty);
                self.set(to, Rv::Use(v), at);
            }
            EK::NeverEnds(a) => {
                self.run_for_its_effects(a);
                self.end(End::Never);
                self.go_on_where_nothing_gets();
            }
            EK::Unsize(a) => {
                let t = self.ty(a.ty);
                let v = self.value(a);
                self.set(to, Rv::Unsize(v, t, ty), at);
            }
            EK::AddressOfFn(a) => {
                let t = self.ty(a.ty);
                self.run_for_its_effects(a);
                self.set(to, Rv::FnPtr(t, ty), at);
            }
            EK::Contract(..) => self.unit(to, at),
            EK::Error => {
                self.end(End::Never);
                self.go_on_where_nothing_gets();
            }
            _ => unreachable!("{:?}", e.kind),
        }
    }
    fn unit(&mut self, to: Place, at: Span) {
        if self.place_ty(to).is_unit() {
            self.set(to, Rv::Use(Val::Con(Con::AllInItsType, Ty::unit())), at);
        }
    }
    fn kept_apart(&mut self, v: Val, t: Ty, at: Span) -> Val {
        match v {
            Val::Move(p) if p.path.is_empty() && self.vars[p.local as usize].name.is_none() => v,
            _ => {
                let l = self.local(t, at);
                self.set(Place::of(l), Rv::Use(v), at);
                Val::Move(Place::of(l))
            }
        }
    }
    fn temp_value(&mut self, v: Val, yes: Blk, no: Blk) {
        self.end(End::Switch(v, Ty::bool(), keep_all(vec![(0, no)]), yes));
    }
    fn has_something_that_can_change_while_shared(&mut self, e: E<'a>) -> bool {
        match e.kind {
            EK::Tuple(l) | EK::Array(l) => l.iter().any(|a| self.has_something_that_can_change_while_shared(a)),
            EK::Adt(_, _, l, None) => l.iter().any(|a| self.has_something_that_can_change_while_shared(a.1)),
            EK::Call(f, l) if as_ctor_ty(self.cx.full(f.ty)) => l.iter().any(|a| self.has_something_that_can_change_while_shared(a)),
            EK::OfWrittenType(a, _) => self.has_something_that_can_change_while_shared(a),
            EK::Fn(_) => false,
            _ => {
                let t = self.ty(e.ty);
                !is_frozen(self.cx, t, 0)
            }
        }
    }
    fn keeps(&mut self, e: E<'a>) -> bool {
        match e.kind {
            EK::IntCharOrBool(_) | EK::Float(_) | EK::Str(_) | EK::Bytes(_) | EK::ConstParam(_) => true,
            EK::Fn(_) => as_ctor_ty(e.ty),
            EK::Const(..) => {
                let t = self.ty(e.ty);
                !may_drop(self.cx, &mut self.known, t) && is_frozen(self.cx, t, 0)
            }
            EK::Neg(a) => matches!(a.kind, EK::IntCharOrBool(_) | EK::Float(_)),
            EK::AddressOfFn(a) => matches!(a.kind, EK::Fn(_)),
            EK::Closure(n) => self.env.captures[n as usize].is_empty(),
            EK::Cast(a) | EK::OfWrittenType(a, _) | EK::Unsize(a) => self.keeps(a),
            EK::Tuple(l) | EK::Array(l) => l.iter().all(|a| self.keeps(a)),
            EK::Repeat(a, _) => self.keeps(a),
            EK::Ref(false, a) => !is_place(a) && self.keeps(a) || matches!(a.kind, EK::Deref(b) if self.keeps(b)),
            EK::Adt(a, _, l, None) => adt(a).lang.is_none_or(|l| l.str() != "unsafe_cell") && adt(a).shape != Shape::Union && l.iter().all(|a| self.keeps(a.1)) && impls_for(t_drop(), head_of(self.cx.full(e.ty))).next().is_none(),
            EK::Call(f, l) => matches!(*self.cx.full(f.ty), Kind::FnDef(n, _) if as_ctor(n).is_some_and(|(a, _)| adt(a).lang.is_none_or(|l| l.str() != "unsafe_cell"))) && impls_for(t_drop(), head_of(self.cx.full(e.ty))).next().is_none() && l.iter().all(|a| self.keeps(a)),
            EK::Block([], Some(a)) => self.keeps(a),
            _ => false,
        }
    }

    fn declare(&mut self, n: u32) -> Loc {
        let it = &self.env.checked.locals[n as usize];
        let ty = self.ty(it.ty);
        self.vars.push(Var { ty, name: Some(it.name), mutable: it.mutable, span: it.span });
        let l = self.vars.len() as Loc - 1;
        self.var_of_local[n as usize] = Some(l);
        l
    }
    fn scoped(&mut self, all: &[St<'a>], last: Option<E<'a>>, to: Place, at: Span) {
        let (vars, temps) = (self.var_scope, self.temp_scope);
        self.scopes.push(Scope { ends: vec![] });
        self.var_scope = self.scopes.len() - 1;
        for s in all {
            let how_many_before = self.temps_as_long_as_the_variable.len();
            self.scopes.push(Scope { ends: vec![] });
            self.temp_scope = self.scopes.len() - 1;
            match *s {
                St::Expr(e) => self.run_for_its_effects(e),
                St::Let(p, init, els, said, span) => self.let_(p, init, els, said, span),
            }
            self.pop();
            self.temp_scope = temps;
            self.temps_as_long_as_the_variable.truncate(how_many_before);
        }
        match last {
            Some(e) => {
                // WHY: in Rust before 2024, what the last expression works with outlives the variables here.
                if module(self.env.checked.module).rust {
                    self.fill_empty(to, e);
                } else {
                    let v = self.var_scope;
                    self.scopes.push(Scope { ends: vec![] });
                    self.temp_scope = self.scopes.len() - 1;
                    self.fill_empty(to, e);
                    self.pop();
                    self.var_scope = v;
                }
            }
            None => self.unit(to, at),
        }
        self.pop();
        (self.var_scope, self.temp_scope) = (vars, temps);
    }
    fn let_(&mut self, p: Pt<'a>, init: Option<E<'a>>, els: Option<E<'a>>, said: Option<Ty>, span: Span) {
        let Some(e) = init else {
            each_binding(p, &mut |n, _| {
                let l = self.declare(n);
                self.ends(self.var_scope, l);
            });
            if let (PK::Bind { local: n, .. }, Some(t)) = (p.kind, said) {
                self.written_types_with_lives.push((self.var_of_local[n as usize].unwrap(), t));
            }
            return;
        };
        self.extend(e, binds_by_ref(p));
        if let PK::Bind { local: n, by_ref: None, sub: None } = p.kind {
            let l = self.declare(n);
            self.var_of_local[n as usize] = None;
            self.written_types_with_lives.extend(said.map(|t| (l, t)));
            self.fill_empty(Place::of(l), e);
            self.var_of_local[n as usize] = Some(l);
            return self.ends(self.var_scope, l);
        }
        if let (PK::Wild, None) = (p.kind, said) {
            // WHY: `let _ = f()` drops what `f` returns at the end of the statement.
            self.run_for_its_effects(e);
            return;
        }
        let from = self.place_or_temp(e);
        self.written_types_of_patterns.extend(said.map(|t| (from, t)));
        match els {
            None => self.bind(from, p, None),
            Some(x) => {
                let (no, on) = (self.block(), self.block());
                self.bind(from, p, Some(no));
                self.goto(on);
                self.at = no;
                let l = self.local(Ty::never(), span);
                let was = std::mem::take(&mut self.scopes[self.var_scope].ends);
                let mut names = vec![];
                each_binding(p, &mut |n, _| names.push(n));
                let bound_by_the_pattern: Vec<Loc> = names.iter().filter_map(|n| self.var_of_local[*n as usize]).collect();
                self.scopes[self.var_scope].ends = was.iter().copied().filter(|x| !bound_by_the_pattern.contains(&x.0)).collect();
                // WHY: in `let .. else`, what the value was made with is dropped before the `else` runs.
                let temps = std::mem::take(&mut self.scopes[self.temp_scope].ends);
                self.finish(temps.clone(), span);
                self.with_temps_of_its_own(|s| s.fill_empty(Place::of(l), x));
                self.end(End::Never);
                self.scopes[self.temp_scope].ends = temps;
                self.scopes[self.var_scope].ends = was;
                self.at = on;
            }
        }
    }
    fn extend(&mut self, e: E<'a>, whole: bool) {
        if whole {
            self.extend_place(e);
        }
        match e.kind {
            EK::Ref(_, a) | EK::RawRef(_, a) => {
                self.extend(a, false);
                self.extend_place(a);
            }
            EK::Tuple(l) | EK::Array(l) => l.iter().for_each(|a| self.extend(a, false)),
            EK::Adt(_, _, l, _) => l.iter().for_each(|a| self.extend(a.1, false)),
            EK::Cast(a) | EK::OfWrittenType(a, _) | EK::Unsize(a) => self.extend(a, false),
            EK::Block(_, Some(a)) => self.extend(a, false),
            EK::If(_, a, Some(b)) => {
                self.extend(a, false);
                self.extend(b, false);
            }
            EK::Match(_, arms) => arms.iter().for_each(|a| self.extend(a.body, false)),
            EK::Call(f, l) if as_ctor_ty(f.ty) => l.iter().for_each(|a| self.extend(a, false)),
            // WHY: `&mut temp()` can become `&mut *&mut temp()` when it's lent on, and `temp()` has to last as long in there.
            EK::Deref(a) => self.extend(a, false),
            _ => {}
        }
    }
    fn extend_place(&mut self, mut e: E<'a>) {
        loop {
            self.temps_as_long_as_the_variable.push(e);
            match e.kind {
                EK::Field(a, _) | EK::Index(a, _) | EK::Deref(a) | EK::Ref(_, a) | EK::DerefByTrait(_, a) | EK::IndexByTrait(_, a, _) | EK::Unsize(a) => e = a,
                _ => return,
            }
        }
    }

    fn cond(&mut self, e: E<'a>, yes: Blk, no: Blk) {
        match e.kind {
            EK::And(a, b) => {
                let on = self.block();
                self.cond(a, on, no);
                self.at = on;
                self.cond(b, yes, no);
            }
            EK::Or(a, b) if !has_let(e) => {
                let on = self.block();
                self.cond(a, yes, on);
                self.at = on;
                self.cond(b, yes, no);
            }
            EK::Not(a) if *self.cx.full(a.ty) == Kind::Bool && !has_let(a) => self.cond(a, no, yes),
            EK::Let(p, x) => {
                let from = self.place_or_temp(x);
                self.bind(from, p, Some(no));
                self.goto(yes);
                self.go_on_where_nothing_gets();
            }
            _ => {
                let mut v = Val::Con(Con::int(0), Ty::bool());
                self.with_temps_of_its_own(|s| {
                    v = s.value(e);
                    // WHY: the switch comes after the temporaries are dropped, and it can be read from one of them.
                    if let (true, Val::Copy(p)) = (is_place(e) || matches!(e.kind, EK::Field(..)), v) {
                        let l = s.local(Ty::bool(), e.span);
                        s.set(Place::of(l), Rv::Use(Val::Copy(p)), e.span);
                        v = Val::Copy(Place::of(l));
                    }
                });
                self.temp_value(v, yes, no);
                self.go_on_where_nothing_gets();
            }
        }
    }
    fn bind(&mut self, from: Place, p: Pt<'a>, none: Option<Blk>) {
        let on = self.block();
        let mut t = Tree { arms_that_are_reached: vec![Some(on)], guards: vec![None], if_nothing_fits: none, hidden: false, span: p.span, seen: 0, known: vec![] };
        let mut names = vec![];
        each_binding(p, &mut |n, _| if !names.contains(&n) { names.push(n) });
        for n in &names {
            self.declare(*n);
        }
        self.test_the_first_case(&mut t, vec![Case { tests: vec![(from, p)], binds: vec![], arm: 0 }]);
        self.at = on;
        for n in names {
            let l = self.var_of_local[n as usize].unwrap();
            self.ends(self.var_scope, l);
        }
    }
    fn matching(&mut self, to: Place, x: E<'a>, arms: &[Arm<'a>], at: Span) {
        let from = self.place_or_temp(x);
        if arms.is_empty() {
            self.end(End::Never);
            return self.go_on_where_nothing_gets();
        }
        let on = self.block();
        for a in arms {
            each_binding(a.pat, &mut |n, _| if self.var_of_local[n as usize].is_none() { self.declare(n); });
        }
        let mut t = Tree {
            arms_that_are_reached: vec![None; arms.len()], guards: arms.iter().map(|a| a.guard).collect(),
            if_nothing_fits: None, hidden: false, span: at, seen: 0, known: vec![],
        };
        let cases = arms.iter().enumerate().map(|(i, a)| Case { tests: vec![(from, a.pat)], binds: vec![], arm: i }).collect();
        self.test_the_first_case(&mut t, cases);
        for (a, b) in arms.iter().zip(t.arms_that_are_reached) {
            let Some(b) = b else { continue };
            self.at = b;
            let vars = self.var_scope;
            self.scopes.push(Scope { ends: vec![] });
            self.var_scope = self.scopes.len() - 1;
            let mut names = vec![];
            each_binding(a.pat, &mut |n, _| if !names.contains(&n) { names.push(n) });
            for n in names {
                let l = self.var_of_local[n as usize].unwrap();
                self.ends(self.var_scope, l);
            }
            self.with_temps_of_its_own(|s| s.fill_empty(to, a.body));
            self.pop();
            self.var_scope = vars;
            self.goto(on);
        }
        self.at = on;
    }
    fn test_the_first_case(&mut self, t: &mut Tree<'a>, mut cases: Vec<Case<'a>>) {
        t.seen += 1;
        if t.seen > 60_000 {
            error(t.span, "these patterns are too much to work out");
            return;
        }
        let Some(first) = cases.first_mut() else {
            match t.if_nothing_fits {
                Some(b) => self.goto(b),
                None => {
                    if !t.hidden {
                        t.hidden = true;
                        error(t.span, "these patterns don't cover everything");
                    }
                    self.end(End::Never);
                }
            }
            return;
        };
        self.take_apart_what_always_fits(first);
        let Some(&(p, pat)) = first.tests.first() else {
            let c = cases.remove(0);
            return self.go_on_with_the_arm(t, c, cases);
        };
        if let PK::Or(_) = pat.kind {
            let c = cases.remove(0);
            return self.test_the_first_case(t, one_for_each_alternative(c, 0).chain(cases).collect());
        }
        let mut i = 0;
        while i < cases.len() {
            self.take_apart_what_always_fits(&mut cases[i]);
            match cases[i].tests.iter().position(|x| p.starts_with(x.0) && matches!(x.1.kind, PK::Or(_))) {
                Some(k) => {
                    let c = cases.remove(i);
                    let more: Vec<Case<'a>> = one_for_each_alternative(c, k).collect();
                    cases.splice(i..i, more);
                }
                None => i += 1,
            }
        }
        let test = self.test(pat);
        let known = t.known.len();
        if !matches!(test, Test::Range { .. }) {
            t.known.push(Known { place: p, of_how_many: false, can_still_be: vec![] });
        }
        match test {
            Test::Variant(_) => {
                let Kind::Adt(a, _) = *self.ty(pat.ty) else { return };
                let mut named: Vec<u32> = vec![];
                for c in &cases {
                    for (q, x) in &c.tests {
                        if let (true, PK::Fields(v, _)) = (*q == p, x.kind) {
                            if !named.contains(&v) {
                                named.push(v);
                            }
                        }
                    }
                }
                let d = self.local(Ty::int(Int::Isize), pat.span);
                self.set(Place::of(d), Rv::VariantIndex(p), pat.span);
                let from = self.at;
                let mut to = vec![];
                for v in &named {
                    let b = self.block();
                    to.push((*v as i128, b));
                    self.at = b;
                    let left = cases.iter().filter_map(|c| self.with_variant(c, p, a, *v)).collect();
                    self.test_the_first_case(t, left);
                }
                let other = self.block();
                self.at = other;
                if named.len() < adt(a).variants.len() {
                    let left = cases.iter().filter(|c| !c.tests.iter().any(|x| x.0 == p)).cloned().collect();
                    self.test_the_first_case(t, left);
                } else {
                    self.end(End::Never);
                }
                self.at = from;
                self.end(End::Switch(Val::Copy(Place::of(d)), Ty::int(Int::Isize), keep_all(to), other));
            }
            Test::Range { of_how_many: len, from: lo, to: hi } => self.test_a_number(t, cases, p, pat, len, lo, hi),
            Test::EqualsConst(e) => {
                let ok = self.local(Ty::bool(), pat.span);
                self.equal(ok, p, e);
                let (yes, no) = (self.block(), self.block());
                self.temp_value(Val::Copy(Place::of(ok)), yes, no);
                let same = |x: &Pt<'a>| matches!(x.kind, PK::Is(f) if same_con(e, f));
                let is_another_text = |x: &Pt<'a>| !same(x) && matches!((x.kind, e.kind), (PK::Is(Ex { kind: EK::Str(_), .. }), EK::Str(_)));
                self.at = yes;
                let left = cases.iter().filter_map(|c| {
                    let mut c = c.clone();
                    if c.tests.iter().any(|x| x.0 == p && is_another_text(&x.1)) {
                        return None;
                    }
                    c.tests.retain(|x| x.0 != p || !same(&x.1));
                    Some(c)
                }).collect();
                self.test_the_first_case(t, left);
                self.at = no;
                let left = cases.iter().filter(|c| !c.tests.iter().any(|x| x.0 == p && same(&x.1))).cloned().collect();
                self.test_the_first_case(t, left);
            }
            Test::Float(lo, hi, closed) => {
                let ty = self.ty(pat.ty);
                let mut on = self.block();
                let no = self.block();
                let f = |v| Val::Con(Con::Float(v), ty);
                let mut checks = vec![];
                if let Some(v) = lo {
                    checks.push((BinOp::Ge, v));
                }
                if let Some(v) = hi {
                    checks.push((if closed { BinOp::Le } else { BinOp::Lt }, v));
                }
                for (op, v) in checks {
                    let ok = self.local(Ty::bool(), pat.span);
                    self.set(Place::of(ok), Rv::Bin(op, keep([Val::Copy(p), f(v)]), ty, ty), pat.span);
                    self.temp_value(Val::Copy(Place::of(ok)), on, no);
                    self.at = on;
                    on = self.block();
                }
                self.goto(on);
                self.at = on;
                let mut yes = cases.clone();
                yes[0].tests.remove(0);
                self.test_the_first_case(t, yes);
                self.at = no;
                cases.remove(0);
                self.test_the_first_case(t, cases);
            }
        }
        t.known.truncate(known);
    }
    #[allow(clippy::too_many_arguments)]
    fn test_a_number(&mut self, t: &mut Tree<'a>, cases: Vec<Case<'a>>, p: Place, pat: Pt<'a>, len: bool, lo: i128, hi: i128) {
        let ty = if len { Ty::usize() } else { self.ty(pat.ty) };
        let known = t.known.iter().rposition(|k| k.place == p && k.of_how_many == len && !k.can_still_be.is_empty());
        let rest: NumbersLeft = known.map_or_else(|| whole(ty), |k| t.known[k].can_still_be.clone());
        let v = if len {
            let l = self.local(ty, pat.span);
            self.set(Place::of(l), Rv::Len(p), pat.span);
            Val::Copy(Place::of(l))
        } else {
            Val::Copy(p)
        };
        let mut single_numbers_for_one_switch: Vec<i128> = vec![];
        if lo == hi {
            for c in &cases {
                for (q, x) in &c.tests {
                    if *q == p {
                        if let Test::Range { from: a, to: b, .. } = self.test(x) {
                            if a == b && !single_numbers_for_one_switch.contains(&a) {
                                single_numbers_for_one_switch.push(a);
                            }
                        }
                    }
                }
            }
        }
        let ranges: Vec<(i128, i128)> = if lo == hi { single_numbers_for_one_switch.iter().map(|v| (*v, *v)).collect() } else { vec![(lo, hi)] };
        let depth = t.known.len();
        let from = self.at;
        let mut to = vec![];
        let mut yes = 0;
        for (lo, hi) in &ranges {
            let b = self.block();
            to.push((in_order(ty, *lo), b));
            yes = b;
            self.at = b;
            let left: Vec<Case<'a>> = cases.iter().filter_map(|c| self.with_range(c, p, *lo, *hi)).collect();
            let inside = only_inside_or_outside(&rest, *lo, *hi, true);
            if inside.is_empty() {
                self.end(End::Never);
                continue;
            }
            t.known.push(Known { place: p, of_how_many: len, can_still_be: inside });
            self.test_the_first_case(t, left);
            t.known.truncate(depth);
        }
        let other = self.block();
        self.at = other;
        let mut out = rest.clone();
        for (lo, hi) in &ranges {
            out = only_inside_or_outside(&out, *lo, *hi, false);
        }
        if out.is_empty() {
            self.end(End::Never);
        } else {
            let left: Vec<Case<'a>> = cases
                .iter()
                .filter(|c| {
                    !c.tests.iter().any(|(q, x)| {
                        let Test::Range { from: a, to: b, .. } = (if *q == p { self.test(x) } else { return false }) else { return false };
                        ranges.iter().any(|(lo, hi)| *lo <= a && b <= *hi) || only_inside_or_outside(&out, a, b, true).is_empty()
                    })
                })
                .cloned()
                .collect();
            t.known.push(Known { place: p, of_how_many: len, can_still_be: out });
            self.test_the_first_case(t, left);
            t.known.truncate(depth);
        }
        self.at = from;
        if lo == hi {
            return self.end(End::Switch(v, ty, keep_all(to), other));
        }
        let (min, max) = (rest.first().map_or(lo, |r| r.0), rest.last().map_or(hi, |r| r.1));
        for (op, end, needed) in [(BinOp::Ge, lo, min < lo), (BinOp::Le, hi, max > hi)] {
            if needed {
                let ok = self.local(Ty::bool(), pat.span);
                self.set(Place::of(ok), Rv::Bin(op, keep([v, Val::Con(Con::int(in_order(ty, end)), ty)]), ty, ty), pat.span);
                let on = self.block();
                self.temp_value(Val::Copy(Place::of(ok)), on, other);
                self.at = on;
            }
        }
        self.goto(yes);
    }
    fn go_on_with_the_arm(&mut self, t: &mut Tree<'a>, mut c: Case<'a>, others: Vec<Case<'a>>) {
        let guard = t.guards[c.arm];
        c.binds.iter_mut().for_each(|b| b.2 = with_least(t, b.2));
        let lent = self.lent_to_the_guard.len();
        for (n, how, p, span) in &c.binds {
            let l = Place::of(self.var_of_local[*n as usize].unwrap());
            let v = self.vars[l.local as usize];
            let copies = self.copies(v.ty);
            if guard.is_some() && (if how.is_some() { *how == Some(true) } else { !copies || v.mutable }) {
                let mut from = *p;
                if let Some(m) = how {
                    self.set(l, Rv::Ref(*m, *p), *span);
                    from = l;
                }
                let r = Place::of(self.local(v.ty.refer(false), *span));
                self.set(r, Rv::Ref(false, from), *span);
                self.lent_to_the_guard.push((*n, r.deref(v.ty)));
                continue;
            }
            let v = match how {
                Some(m) => Rv::Ref(*m, *p),
                None if copies => Rv::Use(Val::Copy(*p)),
                None => Rv::Use(Val::Move(*p)),
            };
            self.set(l, v, *span);
        }
        let to = *t.arms_that_are_reached[c.arm].get_or_insert_with(|| {
            self.blocks.push(Block { steps: vec![], end: End::Never, span: Span(0) });
            self.blocks.len() as Blk - 1
        });
        let Some(g) = guard else { return self.goto(to) };
        // WHY: which arms are left was found out before the guard runs, and what the arm binds was copied before it. So the guard mustn't
        // change any of it.
        let held = Place::of(self.local(Ty::unit(), g.span));
        self.unit(held, g.span);
        let on: Vec<Place> = t.known.iter().map(|k| k.place).chain(c.binds.iter().filter(|b| b.1.is_none()).map(|b| b.2)).collect();
        for p in &on {
            self.step(Step::KeepFixed { place: *p, while_used: held.local }, g.span);
        }
        let (yes, no) = (self.block(), self.block());
        self.cond(g, yes, no);
        self.lent_to_the_guard.truncate(lent);
        for b in [no, yes] {
            self.at = b;
            // WHY: this comes after the guard, so they stay fixed for as long as it runs.
            for p in &on {
                self.step(Step::KeepFixed { place: *p, while_used: held.local }, g.span);
            }
        }
        for (n, how, p, span) in &c.binds {
            let l = Place::of(self.var_of_local[*n as usize].unwrap());
            let v = self.vars[l.local as usize];
            let copies = self.copies(v.ty);
            if how.is_none() && (!copies || v.mutable) {
                self.set(l, Rv::Use(if copies { Val::Copy(*p) } else { Val::Move(*p) }), *span);
            }
        }
        self.goto(to);
        self.at = no;
        for (n, _, _, span) in &c.binds {
            self.step(Step::Dead(self.var_of_local[*n as usize].unwrap()), *span);
        }
        self.test_the_first_case(t, others);
    }
    fn take_apart_what_always_fits(&mut self, c: &mut Case<'a>) {
        let mut i = 0;
        while i < c.tests.len() {
            let (p, pat) = c.tests[i];
            match pat.kind {
                PK::Wild => {
                    c.tests.remove(i);
                }
                PK::Bind { local: n, by_ref: how, sub } => {
                    c.binds.push((n, how, p, pat.span));
                    match sub {
                        Some(s) => c.tests[i] = (p, s),
                        None => {
                            c.tests.remove(i);
                        }
                    }
                }
                PK::Deref(q) => {
                    let ty = self.ty(q.ty);
                    c.tests[i] = (p.deref(ty), q);
                }
                PK::Fields(v, l) => {
                    let base = match *self.ty(pat.ty) {
                        Kind::Adt(a, _) if adt(a).shape == Shape::Enum => {
                            if adt(a).variants.len() > 1 {
                                i += 1;
                                continue;
                            }
                            let ty = self.ty(pat.ty);
                            p.to(Pj::AsVariant(v), ty)
                        }
                        _ => p,
                    };
                    let more: Vec<(Place, Pt<'a>)> = l.iter().map(|(n, q)| ({ let t = self.ty(q.ty); self.as_held_by_this_closure(base.field(*n, t)) }, *q)).collect();
                    c.tests.splice(i..=i, more);
                }
                PK::Slice(a, rest, b) => {
                    let t = self.ty(pat.ty);
                    let fixed = matches!(*t, Kind::Array(..));
                    if !fixed && !(a.is_empty() && b.is_empty() && rest.is_some()) {
                        i += 1;
                        continue;
                    }
                    let n = if let Kind::Array(_, n) = *t { if let Kind::Const(n) = *n { Some(n) } else { None } } else { None };
                    if n.is_some_and(|n| if rest.is_some() { n < (a.len() + b.len()) as i128 } else { n != (a.len() + b.len()) as i128 }) {
                        error(pat.span, format!("this has {} elements", n.unwrap()));
                    }
                    let more = self.elements(p, pat);
                    c.tests.splice(i..=i, more);
                }
                _ => i += 1,
            }
        }
    }
    fn elements(&mut self, p: Place, pat: Pt<'a>) -> Vec<(Place, Pt<'a>)> {
        let PK::Slice(a, rest, b) = pat.kind else { return vec![] };
        let (Kind::Slice(e) | Kind::Array(e, _)) = *self.ty(pat.ty) else { return vec![] };
        let mut out: Vec<(Place, Pt<'a>)> = vec![];
        for (i, q) in a.iter().enumerate() {
            out.push((p.to(Pj::Nth { at: i as u64, len_at_least: 0 }, e), q));
        }
        if let Some(Some(q)) = rest {
            let t = self.ty(q.ty);
            out.push((p.to(Pj::Rest { without_first: a.len() as u64, without_last: b.len() as u64 }, t), q));
        }
        let len = array_len(self.ty(pat.ty));
        for (i, q) in b.iter().enumerate() {
            let last = (b.len() - i) as u64;
            out.push((p.to(len.map_or(Pj::NthLastOfSlice { at_from_1: last, len_at_least: 0 }, |n| Pj::Nth { at: n.saturating_sub(last), len_at_least: 0 }), e), q));
        }
        out
    }
    fn test(&mut self, p: Pt<'a>) -> Test<'a> {
        match p.kind {
            PK::Fields(v, _) => Test::Variant(v),
            PK::Is(e) => match self.number_if_known(e) {
                Some(v) => {
                    let v = in_order(self.ty(p.ty), v);
                    Test::Range { of_how_many: false, from: v, to: v }
                }
                None => Test::EqualsConst(e),
            },
            PK::Range { from: a, to: b, with_end: closed } => {
                let t = self.ty(p.ty);
                let all = whole(t);
                let (a, b) = (a.map(|a| in_order(t, a)), b.map(|b| in_order(t, b)));
                let hi = b.map_or(all.last().unwrap().1, |b| if closed { b } else { b - 1 });
                Test::Range { of_how_many: false, from: a.unwrap_or(all[0].0), to: hi }
            }
            PK::FloatRange { from: a, to: b, with_end: closed } => Test::Float(a, b, closed),
            PK::Slice(a, rest, b) => {
                let n = (a.len() + b.len()) as i128;
                Test::Range { of_how_many: true, from: n, to: if rest.is_some() { u64::MAX as i128 } else { n } }
            }
            _ => unreachable!(),
        }
    }
    fn number_if_known(&mut self, e: E<'a>) -> Option<i128> {
        match e.kind {
            EK::IntCharOrBool(v) => Some(v),
            EK::Neg(a) => self.number_if_known(a).map(|v| -v),
            EK::Block([], Some(a)) => self.number_if_known(a),
            EK::Const(c, args, _) if matches!(*self.ty(e.ty), Kind::Int(_) | Kind::Char | Kind::Bool) => {
                // WHY: if `konst` can't tell what it is, it's compared while the program runs.
                crate::konst::value_of(c, args)
            }
            _ => None,
        }
    }
    fn with_variant(&mut self, c: &Case<'a>, p: Place, a: u32, v: u32) -> Option<Case<'a>> {
        let mut c = c.clone();
        while let Some(i) = c.tests.iter().position(|x| x.0 == p) {
            let PK::Fields(w, l) = c.tests[i].1.kind else { return None };
            if w != v {
                return None;
            }
            let ty = self.ty(c.tests[i].1.ty);
            let _ = a;
            let base = p.to(Pj::AsVariant(v), ty);
            let more: Vec<(Place, Pt<'a>)> = l.iter().map(|(n, q)| ({ let t = self.ty(q.ty); self.as_held_by_this_closure(base.field(*n, t)) }, *q)).collect();
            c.tests.splice(i..=i, more);
        }
        Some(c)
    }
    fn with_range(&mut self, c: &Case<'a>, p: Place, lo: i128, hi: i128) -> Option<Case<'a>> {
        let mut c = c.clone();
        let mut i = 0;
        while i < c.tests.len() {
            let (q, x) = c.tests[i];
            if q != p {
                i += 1;
                continue;
            }
            let Test::Range { of_how_many: len, from: a, to: b } = self.test(x) else {
                i += 1;
                continue;
            };
            if b < lo || a > hi {
                return None;
            }
            if a <= lo && hi <= b {
                let more = if len { self.elements(p, x) } else { vec![] };
                c.tests.splice(i..=i, more);
            } else {
                i += 1;
            }
        }
        Some(c)
    }
    fn equal(&mut self, ok: Loc, p: Place, e: E<'a>) {
        let at = e.span;
        let t = self.place_ty(p);
        let r = |s: &mut Self, p: Place, t: Ty| {
            let l = s.local(t.refer(false), at);
            s.set(Place::of(l), Rv::Ref(false, p), at);
            Val::Move(Place::of(l))
        };
        if is_plain(t) {
            let v = self.value(e);
            return self.set(Place::of(ok), Rv::Bin(BinOp::Eq, keep([Val::Copy(p), v]), t, t), at);
        }
        let v = self.value(e);
        let vt = self.ty(e.ty);
        let hold = self.local(vt, at);
        self.set(Place::of(hold), Rv::Use(v), at);
        // WHY: the `str` itself is matched here, without the reference to it, but the constant is still a `&str`.
        let (x, y, t) = if *t == Kind::Str {
            (r(self, p, t), Val::Copy(Place::of(hold)), t)
        } else {
            (r(self, p, t), r(self, Place::of(hold), vt), t)
        };
        let f = trait_(t_eq()).fns[0].1;
        self.step(Step::Call(Place::of(ok), Callee::Fn(f, list(&[t, t]), None), keep_all(vec![x, y])), at);
    }
}
// WHY: the first and the last of a list only count as two different places, which can be lent at once, if it's known how many there are at
// least.
fn with_least(t: &Tree, p: Place) -> Place {
    let mut out = Place::of(p.local);
    for (i, (pj, ty)) in p.path.iter().enumerate() {
        let list = Place { local: p.local, path: &p.path[..i] };
        let least = || t.known.iter().rev().find(|k| k.of_how_many && k.place == list).and_then(|k| k.can_still_be.first()).map_or(0, |r| r.0 as u64);
        out = out.to(match *pj {
            Pj::Nth { at, .. } => Pj::Nth { at, len_at_least: least() },
            Pj::NthLastOfSlice { at_from_1, .. } => Pj::NthLastOfSlice { at_from_1, len_at_least: least() },
            pj => pj,
        }, *ty);
    }
    out
}
fn one_for_each_alternative<'a>(c: Case<'a>, at: usize) -> impl Iterator<Item = Case<'a>> {
    let (p, pat) = c.tests[at];
    let PK::Or(all) = pat.kind else { unreachable!() };
    all.iter().map(move |q| {
        let mut c = c.clone();
        c.tests[at] = (p, q);
        c
    })
}
// WHY: the numbers of `u128` don't fit in ours, so while they're compared the lowest stands for 0. Done twice, it's the number
// itself again.
fn in_order(t: Ty, v: i128) -> i128 {
    if *t == Kind::Int(Int::U128) { v ^ i128::MIN } else { v }
}
fn whole(t: Ty) -> NumbersLeft {
    match *t {
        Kind::Bool => vec![(0, 1)],
        Kind::Char => vec![(0, 0xd7ff), (0xe000, 0x10ffff)],
        Kind::Int(i) => {
            let bits = i.size() * 8;
            vec![match (bits, i.signed()) {
                (128, _) => (i128::MIN, i128::MAX),
                (_, true) => (-(1 << (bits - 1)), (1 << (bits - 1)) - 1),
                _ => (0, (1 << bits) - 1),
            }]
        }
        _ => vec![(i128::MIN, i128::MAX)],
    }
}
fn only_inside_or_outside(r: &NumbersLeft, lo: i128, hi: i128, inside: bool) -> NumbersLeft {
    let mut out = vec![];
    for (a, b) in r {
        if inside {
            let (a, b) = ((*a).max(lo), (*b).min(hi));
            if a <= b {
                out.push((a, b));
            }
        } else {
            if *a < lo {
                out.push((*a, (*b).min(lo - 1)));
            }
            if *b > hi {
                out.push(((*a).max(hi + 1), *b));
            }
        }
    }
    out
}
fn same_con(a: E, b: E) -> bool {
    match (a.kind, b.kind) {
        (EK::Str(a), EK::Str(b)) | (EK::Bytes(a), EK::Bytes(b)) => a == b,
        (EK::Const(a, x, _), EK::Const(b, y, _)) => a == b && x == y,
        (EK::Float(a), EK::Float(b)) => a == b,
        (EK::Neg(a), EK::Neg(b)) => same_con(a, b),
        _ => std::ptr::eq(a, b),
    }
}
pub fn each_binding(p: &Pat, f: &mut dyn FnMut(u32, Option<bool>)) {
    match p.kind {
        PK::Bind { local: n, by_ref: how, sub } => {
            f(n, how);
            sub.iter().for_each(|s| each_binding(s, f));
        }
        PK::Deref(q) => each_binding(q, f),
        PK::Fields(_, l) => l.iter().for_each(|q| each_binding(q.1, f)),
        PK::Slice(a, rest, b) => a.iter().chain(rest.flatten()).chain(b).for_each(|q| each_binding(q, f)),
        PK::Or(l) => l.iter().for_each(|q| each_binding(q, f)),
        _ => {}
    }
}
fn binds_by_ref(p: Pt) -> bool {
    match p.kind {
        PK::Bind { by_ref: Some(_), .. } => true,
        PK::Bind { by_ref: None, sub: Some(s), .. } => binds_by_ref(s),
        PK::Fields(_, l) => l.iter().any(|q| binds_by_ref(q.1)),
        PK::Slice(a, rest, b) => a.iter().chain(rest.flatten()).chain(b).any(|q| binds_by_ref(q)),
        PK::Or(l) => l.iter().any(|q| binds_by_ref(q)),
        _ => false,
    }
}
fn has_let(e: E) -> bool {
    match e.kind {
        EK::Let(..) => true,
        EK::And(a, b) | EK::Or(a, b) => has_let(a) || has_let(b),
        _ => false,
    }
}
fn as_ctor_ty(t: Ty) -> bool {
    matches!(*t, Kind::FnDef(n, _) if as_ctor(n).is_some())
}
pub fn is_frozen(cx: &mut Infer, t: Ty, depth: u32) -> bool {
    match *t {
        Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Dyn(_) => false,
        Kind::Tuple(l) => l.iter().all(|t| is_frozen(cx, *t, depth + 1)),
        Kind::Array(e, _) | Kind::Slice(e) => is_frozen(cx, e, depth + 1),
        Kind::Adt(a, args) => {
            adt(a).lang.is_none_or(|l| l.str() != "unsafe_cell")
                && depth < 12 && (field_types(a).iter().flatten().all(|f| {
                    let f = cx.normal(f.subst(args), Span(0));
                    is_frozen(cx, f, depth + 1)
                }))
        }
        Kind::Closure(c, args) => closure(c).holds.get().is_some_and(|h| h.iter().all(|t| is_frozen(cx, t.subst(args), depth + 1))),
        _ => true,
    }
}
pub fn method_of_operator(op: BinOp) -> u32 {
    let name = match op {
        BinOp::Eq => "eq",
        BinOp::Ne => "ne",
        BinOp::Lt => "lt",
        BinOp::Le => "le",
        BinOp::Gt => "gt",
        BinOp::Ge => "ge",
        _ => return trait_(op_trait(op, false)).fns[0].1,
    };
    let name = sym(name);
    trait_(op_trait(op, false)).fns.iter().find(|f| f.0 == name).unwrap().1
}

pub fn leave_out_unreached_and_join_blocks(b: &mut Body) {
    let n = b.blocks.len();
    let mut from = vec![0u32; n];
    let mut order = vec![];
    let mut todo = vec![0u32];
    let mut seen = vec![false; n];
    seen[0] = true;
    let target = |b: &Body, mut t: Blk| {
        for _ in 0..n {
            match &b.blocks[t as usize] {
                Block { steps, end: End::Goto(u), .. } if steps.is_empty() && *u != t => t = *u,
                _ => break,
            }
        }
        t
    };
    while let Some(i) = todo.pop() {
        order.push(i);
        let end = match b.blocks[i as usize].end {
            End::Goto(t) => End::Goto(target(b, t)),
            End::Switch(v, t, l, d) => End::Switch(v, t, keep_all(l.iter().map(|(v, x)| (*v, target(b, *x))).collect()), target(b, d)),
            e => e,
        };
        b.blocks[i as usize].end = end;
        end.each(|t| {
            from[t as usize] += 1;
            if !std::mem::replace(&mut seen[t as usize], true) {
                todo.push(t);
            }
        });
    }
    let mut gone = vec![false; n];
    for &i in &order {
        if gone[i as usize] {
            continue;
        }
        while let End::Goto(t) = b.blocks[i as usize].end {
            if from[t as usize] != 1 || t == i || t == 0 {
                break;
            }
            let next = std::mem::replace(&mut b.blocks[t as usize], Block { steps: vec![], end: End::Never, span: Span(0) });
            gone[t as usize] = true;
            b.blocks[i as usize].steps.extend(next.steps);
            b.blocks[i as usize].end = next.end;
        }
    }
    let mut to = vec![0; n];
    let mut out = vec![];
    for &i in &order {
        if !gone[i as usize] {
            to[i as usize] = out.len() as Blk;
            out.push(std::mem::replace(&mut b.blocks[i as usize], Block { steps: vec![], end: End::Never, span: Span(0) }));
        }
    }
    for x in &mut out {
        x.end = match x.end {
            End::Goto(t) => End::Goto(to[t as usize]),
            End::Switch(v, t, l, d) => End::Switch(v, t, keep_all(l.iter().map(|(v, x)| (*v, to[*x as usize])).collect()), to[d as usize]),
            e => e,
        };
    }
    b.blocks = out;
}
