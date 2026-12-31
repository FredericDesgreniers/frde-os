//! Turns a checked body into steps between blocks: in which order things happen, what patterns
//! test, what closures take along, and where values that nobody took are dropped.
use frde_lives::Whole;
use crate::{
    ast::BinOp,
    defs::*,
    infer::{as_ctor, FnTrait, From, Has, Infer, closure},
    mir::*,
    tree::*,
    ty::*,
    util::*,
};

/// Something of the function around a closure that it takes along.
#[derive(Clone, Copy, Debug)]
pub struct Capture {
    pub local: u32,
    pub path: &'static [(Pj, Ty)],
    pub by: By,
    pub ty: Ty,
    /// How the body uses it, which says how often the closure can be called.
    used: By,
    span: Span,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    Ref,
    Mut,
    Value,
}

struct Scope {
    /// What ends here, and whether it's dropped or only gone.
    ends: Vec<(Loc, bool)>,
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
    /// Constants keep what they refer to.
    lasting: bool,
}
struct Build<'a> {
    env: &'a Env<'a>,
    cx: &'a mut Infer,
    /// Which closure this is the body of, from 1.
    me: u32,
    vars: Vec<Var>,
    blocks: Vec<Block>,
    at: Blk,
    scopes: Vec<Scope>,
    var_scope: usize,
    temp_scope: usize,
    exits: Vec<Exit>,
    /// Where the locals of the checked body are here.
    places: Vec<Option<Loc>>,
    /// While the condition of an arm is worked out, what the arm takes is only lent to it.
    lent: Vec<(u32, Place)>,
    /// Values that live as long as the variable that is made from them.
    extended: Vec<E<'a>>,
    /// The first of those stay forever, and so do these locals that they were put in.
    staying: usize,
    outlive_the_const: Vec<Loc>,
    written_types_with_lives: Vec<(Loc, Ty)>,
    written_types_of_patterns: Vec<(Place, Ty)>,
    copies: Map<Ty, bool>,
    ret_ty: Ty,
}

/// The steps of a function or constant, and of each closure in it by its number.
pub fn build(mut c: Checked, of: Whole) -> (Body, Vec<(u32, Body)>) {
    let mut cx = std::mem::take(&mut c.cx);
    // What a closure takes depends on those in it, and on those that were made before it.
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
        let mut t = Taker { c: &c, cx: &mut cx, me: n as u32 + 1, inner: &captures, out: vec![], copies: Map::default() };
        t.value(c.closures[n].body);
        let moves = c.closures[n].moves;
        let mut out = t.out;
        for x in out.iter().filter(|x| moves && x.by == By::Mut) {
            let l = &c.locals[x.local as usize];
            if !l.mutable && x.path.iter().all(|p| p.0 != Pj::Deref) {
                error(x.span, format!("`{0}` can't be changed, because it isn't declared as `mut {0}`", l.name));
            }
        }
        settle_captures(&mut out, moves);
        let kind = out.iter().map(|c| match c.used {
            By::Ref => FnTrait::Fn,
            By::Mut => FnTrait::FnMut,
            By::Value => FnTrait::FnOnce,
        }).max().unwrap_or(FnTrait::Fn);
        let it = closure(c.closures[n].id);
        let _ = it.kind.set(kind);
        let full = |t: Ty| cx.full(t);
        for c in &mut out {
            let t = full(c.path.last().map_or(c.ty, |p| p.1));
            // A reference that is only looked at is held itself, so that the closure can outlive the
            // variable that it was in.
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
        // Like a struct that has itself in it, it would need room without an end.
        if inside.contains(&c.closures[n].id) {
            error(it.at, "this closure would have itself in what it holds");
            out.clear();
        }
        let _ = it.holds.set(out.iter().map(|c| c.ty).collect());
        if let Some(s) = cx.closures.iter().find(|x| x.0 == c.closures[n].id) {
            let _ = it.sig.set((cx.full_all(s.1), cx.full(s.2)));
        }
        // What rests on this closure was only for as long as nobody knew what it holds and how it can be called.
        cx.forget();
        captures[n] = out;
    }
    // Now that it's known what closures are, some things can still turn out wrong.
    for (id, want, at) in std::mem::take(&mut cx.needs) {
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
        error(at, crate::infer::show_pred(&p));
    }
    for p in std::mem::take(&mut cx.pending) {
        if let Pred::Trait(t, a) = p.pred {
            if !is_marker(t) && !failed() {
                error(p.at, format!("more has to be known of `{}` to see whether it is `{}`", cx.full(a[0]), trait_(t).name.sym));
            }
        }
    }
    let mut env = Env { checked: &c, captures, lasting: false };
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
        // Its parameters are behind the closure itself.
        b.written_types_with_lives = cl.written_types_with_lives.iter().enumerate().filter_map(|(i, t)| Some((if i == 0 { 0 } else { i as Loc + 1 }, (*t)?))).collect();
        let b = b.body(&tys, &cl.params, 1, cl.body, cl.span);
        inner.push((id, b));
    }
    env.lasting = matches!(of, Whole::ConstOrStatic(_));
    let params: Vec<Ty> = c.params.iter().map(|p| p.ty).collect();
    let b = Build::new(&env, &mut cx, 0, c.ret).body(&params, &c.params, 0, c.body, c.body.span);
    crate::tables::check_body(of, &b, &inner, &mut cx);
    (b, inner)
}
/// A constant without a name, such as what `&[1, 2]` refers to.
fn build_kept<'a>(env: &Env<'a>, cx: &mut Infer, me: u32, e: E<'a>) -> Body {
    let env = Env { checked: env.checked, captures: env.captures.clone(), lasting: true };
    Build::new(&env, cx, me, e.ty).body(&[], &[], 0, e, e.span)
}

// ---- What closures take along ----

/// Marks a local from around the closure, as long as it isn't known where the closure has it.
const OUTER: u32 = 1 << 31;

struct Taker<'a> {
    c: &'a Checked<'a>,
    cx: &'a mut Infer,
    me: u32,
    inner: &'a [Vec<Capture>],
    out: Vec<Capture>,
    copies: Map<Ty, bool>,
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
    let b = matches!(cx.settled(|cx| cx.proven(t_copy(), list(&[t]))), Has::Yes(_));
    memo.insert(t, b);
    b
}
impl<'a> Taker<'a> {
    fn ours(&self, local: u32) -> bool {
        let mut at = self.c.locals[local as usize].in_closure_or_0;
        // Its own, or of a closure in it.
        while at != 0 {
            if at == self.me {
                return true;
            }
            at = self.c.closures[at as usize - 1].closure_around_or_0;
        }
        false
    }
    fn copy(&mut self, t: Ty) -> bool {
        let t = self.cx.full(t);
        copyable(self.cx, &mut self.copies, t)
    }
    /// The place that this is, if it starts at something from outside. What is worked out on the
    /// way to it is looked at too. What is one of several is taken with all of them.
    fn place(&mut self, e: E<'a>) -> Option<(u32, Vec<(Pj, Ty)>, bool)> {
        match e.kind {
            EK::Local(n) => (!self.ours(n)).then(|| (n, vec![], false)),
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
        // What isn't a place itself can still be behind something that is worked out.
        loop {
            match root.kind {
                EK::Field(a, _) => root = a,
                EK::Index(a, i) => {
                    if !matches!(self.root(a).kind, EK::Local(n) if !self.ours(n)) {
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
        // What is changed or given away behind a shared reference isn't a use of the closure's own.
        self.out.push(Capture { local, path: keep_all(path), by, ty, used: by, span });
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
                let by = match calls(self.cx, t) {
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
                for c in self.inner[n as usize].clone() {
                    if !self.ours(c.local) {
                        let by = if c.by == By::Value && self.copy(c.ty) { By::Ref } else { c.by };
                        self.out.push(Capture { by, used: by, ty: self.cx.full(self.c.locals[c.local as usize].ty), ..c });
                    }
                }
            }
            _ => {}
        }
    }
    /// A pattern takes only what it binds, and looks at what it tests.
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
                    // The fields of a variant are taken with the whole value.
                    let f = if plain { to(EK::Field(e, *i), q.ty) } else { e };
                    any |= if plain { self.pattern(f, q) } else { self.inside(e, q) };
                }
                any
            }
            PK::Slice(a, rest, b) => {
                let mut any = true;
                for q in a.iter().chain(b).chain(rest.flatten()) {
                    any |= self.inside(e, q);
                }
                any
            }
            PK::Or(l) => l.iter().fold(false, |any, q| self.pattern(e, q) | any),
        }
    }
    /// The same, where only the whole can be taken.
    fn inside(&mut self, e: E<'a>, p: Pt<'a>) -> bool {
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
                sub.is_some_and(|s| self.inside(e, s))
            }
            PK::Deref(q) => self.inside(e, q),
            PK::Fields(_, l) => l.iter().fold(true, |any, q| self.inside(e, q.1) | any),
            PK::Slice(a, rest, b) => a.iter().chain(b).chain(rest.flatten()).fold(true, |any, q| self.inside(e, q) | any),
            PK::Or(l) => l.iter().fold(true, |any, q| self.inside(e, q) | any),
            _ => true,
        }
    }
}
/// How something that isn't a plain function is called: in the way that asks the least of it.
fn calls(cx: &mut Infer, t: Ty) -> FnTrait {
    match *t {
        Kind::Closure(c, _) => return closure(c).kind.get().copied().unwrap_or(FnTrait::Fn),
        Kind::Ref(false, _) => return FnTrait::Fn,
        Kind::Ref(true, u) => return calls(cx, cx.full(u)).min(FnTrait::FnMut),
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
        if matches!(cx.has(tr, list(&[t, args])), Has::Yes(From::Given(_) | From::Impl(..) | From::Call(..))) {
            return k;
        }
    }
    FnTrait::FnOnce
}
fn settle_captures(all: &mut Vec<Capture>, moves: bool) {
    for c in all.iter_mut() {
        let ty_at = |i: usize| if i == 0 { c.ty } else { c.path[i - 1].1 };
        let derefs = c.path.iter().position(|p| p.0 == Pj::Deref);
        // Changing what a reference leads to doesn't change the reference, but only one may do it.
        let through_shared = (0..c.path.len()).any(|i| c.path[i].0 == Pj::Deref && matches!(*ty_at(i), Kind::Ref(false, _) | Kind::Ptr(..)));
        if through_shared && c.used > By::Ref {
            c.used = By::Ref;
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
            o.used = o.used.max(c.used);
        } else {
            let mut c = c;
            out.retain(|o| {
                let inside = starts(&c, o);
                if inside {
                    c.by = c.by.max(o.by);
                    c.used = c.used.max(o.used);
                }
                !inside
            });
            out.push(c);
        }
    }
    // Taking the whole of something can't go through a reference to it.
    if out.iter().any(|c| c.by == By::Value && c.path.iter().any(|p| p.0 == Pj::Deref)) {
        settle_captures(&mut out, moves);
    }
    *all = out;
}

pub fn is_place(e: E) -> bool {
    matches!(e.kind, EK::Local(_) | EK::Static(_) | EK::Deref(_) | EK::DerefByTrait(..) | EK::Index(..) | EK::IndexByTrait(..)) || matches!(e.kind, EK::Field(a, _) if is_place(a))
}
/// It only looks something up, so what was worked out before it stays as it is.
fn simple(e: E) -> bool {
    match e.kind {
        EK::IntCharOrBool(_) | EK::Float(_) | EK::Str(_) | EK::Bytes(_) | EK::Local(_) | EK::Static(_) | EK::Const(..) | EK::ConstParam(_) | EK::Fn(_) => true,
        EK::Neg(a) | EK::Not(a) | EK::Ref(_, a) | EK::RawRef(_, a) | EK::Deref(a) | EK::Field(a, _) | EK::Cast(a) | EK::OfWrittenType(a, _) | EK::Unsize(a) => simple(a),
        EK::Bin(_, a, b) | EK::Index(a, b) => simple(a) && simple(b),
        EK::Tuple(l) => l.iter().all(|a| simple(a)),
        _ => false,
    }
}
pub fn is_plain(t: Ty) -> bool {
    matches!(*t, Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Ptr(..) | Kind::Fn(..))
}
/// All closures in a type, and in what those hold.
fn closures_in(t: Ty, out: &mut Vec<u32>) {
    t.walk(&mut |t| if let Kind::Closure(c, _) = *t {
        if !out.contains(&c) {
            out.push(c);
            closure(c).holds.get().into_iter().flatten().for_each(|t| closures_in(*t, out));
        }
    });
}
/// Whether something has to happen when a value of this type goes away, as far as can be said here.
pub fn may_drop(cx: &mut Infer, memo: &mut Map<Ty, bool>, t: Ty) -> bool {
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Error | Kind::Const(_) | Kind::Infer(_) | Kind::At(_) | Kind::In(..) => false,
        Kind::Dyn(_) => true,
        Kind::Slice(e) | Kind::Array(e, _) => may_drop(cx, memo, e),
        Kind::Tuple(l) => l.iter().any(|t| may_drop(cx, memo, *t)),
        Kind::Closure(c, args) => closure(c).holds.get().is_none_or(|h| h.iter().any(|t| may_drop(cx, memo, t.subst(args)))),
        Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) => !copyable(cx, memo, t),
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
            impls_for(t_drop(), head_of(t)).next().is_some() || field_types(a).iter().flatten().any(|f| {
                let f = f.subst(args);
                let f = if f.has(PROJ) { cx.normal(f, Span(0)) } else { f };
                may_drop(cx, memo, f)
            })
        }
    }
}

// ---- Patterns ----

/// One way in which an arm can fit, and what still has to be tested for it.
#[derive(Clone)]
struct Case<'a> {
    tests: Vec<(Place, Pt<'a>)>,
    binds: Vec<(u32, Option<bool>, Place, Span)>,
    arm: usize,
}
/// What a number can still be.
type Rest = Vec<(i128, i128)>;
struct Tree<'a> {
    /// Where each arm goes on, if something can get there.
    arms: Vec<Option<Blk>>,
    guards: Vec<Option<E<'a>>>,
    /// Where to go if nothing fits, or else that is a mistake.
    none: Option<Blk>,
    hidden: bool,
    span: Span,
    seen: usize,
    /// What was found out on the way here: about which place, whether that is how many there are in it, and which numbers it can
    /// still be. Those are left out for what isn't a number.
    known: Vec<(Place, bool, Rest)>,
}
enum Test<'a> {
    Variant(u32),
    /// Numbers from and to, of the value itself or of how many there are in it.
    Range(bool, i128, i128),
    /// Equal to a constant that isn't a number.
    Same(E<'a>),
    Float(Option<f64>, Option<f64>, bool),
}

impl<'a> Build<'a> {
    fn new(env: &'a Env, cx: &'a mut Infer, me: u32, ret: Ty) -> Build<'a> {
        let ret_ty = cx.full(ret);
        Build {
            env, cx, me, ret_ty,
            vars: vec![], blocks: vec![], at: 0, scopes: vec![], var_scope: 0, temp_scope: 0, exits: vec![],
            places: vec![None; env.checked.locals.len()], extended: vec![], staying: 0, outlive_the_const: vec![], written_types_with_lives: vec![], written_types_of_patterns: vec![], copies: Map::default(), lent: vec![],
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
                self.places[n as usize] = Some(l);
            } else {
                self.vars[l as usize].mutable = true;
                self.bind(Place::of(l), p, None);
            }
        }
        // What the last expression works with ends before the parameters do.
        self.scopes.push(Scope { ends: vec![] });
        (self.var_scope, self.temp_scope) = (1, 1);
        // What a constant refers to stays, like for a `let` of it.
        if self.env.lasting {
            self.extend(e, false);
            self.staying = self.extended.len();
        }
        self.make(Place::of(Body::RETURNED), e);
        self.pop();
        self.pop();
        self.end(End::Return);
        let mut b = Body { vars: self.vars, params: params.len(), blocks: self.blocks, outlive_the_const: self.outlive_the_const, written_types_with_lives: self.written_types_with_lives, written_types_of_patterns: self.written_types_of_patterns, span };
        prune(&mut b);
        crate::own::settle_drops(&mut b, self.cx);
        b
    }

    // ---- Small things ----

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
        // Only what never gets a value can still be unknown.
        if u.has(INFER) { u.fold(&mut |t| if let Kind::Infer(_) = *t { Some(Ty::unit()) } else { None }) } else { u }
    }
    fn local(&mut self, ty: Ty, span: Span) -> Loc {
        self.vars.push(Var { ty, name: None, mutable: true, span });
        self.vars.len() as Loc - 1
    }
    /// Works something out and keeps it until the end of the statement, or longer if that was found before.
    /// It goes away before what it was made with, which was there first.
    fn temp(&mut self, e: E<'a>, ty: Ty) -> Loc {
        let l = self.local(ty, e.span);
        self.make(Place::of(l), e);
        let long = self.extended.iter().position(|x| std::ptr::eq(*x, e));
        if long.is_some_and(|n| n < self.staying) {
            if self.changes(e) {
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
        if t.is_unit() || t.is_never() {
            return;
        }
        let drops = may_drop(self.cx, &mut self.copies, t);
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
    /// Nothing gets here, but what follows still has to be somewhere.
    fn nowhere(&mut self) {
        self.at = self.block();
    }
    fn copies(&mut self, t: Ty) -> bool {
        copyable(self.cx, &mut self.copies, t)
    }
    fn take(&mut self, p: Place, t: Ty) -> Val {
        if self.copies(t) { Val::Copy(p) } else { Val::Move(p) }
    }
    fn finish(&mut self, ends: Vec<(Loc, bool)>, span: Span) {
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
    /// End everything down to this depth, on a way that leaves it all.
    fn leave(&mut self, depth: usize, span: Span) {
        for i in (depth..self.scopes.len()).rev() {
            let ends = self.scopes[i].ends.clone();
            self.finish(ends, span);
        }
    }
    /// What happens in here has its own time for what is only needed for a moment.
    fn apart<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (v, t) = (self.var_scope, self.temp_scope);
        self.scopes.push(Scope { ends: vec![] });
        self.temp_scope = self.scopes.len() - 1;
        self.var_scope = self.temp_scope;
        let r = f(self);
        self.pop();
        (self.var_scope, self.temp_scope) = (v, t);
        r
    }

    // ---- Places ----

    fn place(&mut self, e: E<'a>) -> Place {
        let p = self.raw_place(e);
        self.found(p)
    }
    /// Locals from around a closure are what it holds.
    fn found(&mut self, p: Place) -> Place {
        if p.local & OUTER == 0 {
            return p;
        }
        let n = p.local & !OUTER;
        let me = self.me as usize - 1;
        let all = &self.env.captures[me];
        let at = all.iter().position(|c| c.local == n && c.path.len() <= p.path.len() && c.path.iter().zip(p.path).all(|(a, b)| a.0 == b.0));
        let Some(at) = at else {
            // Only parts of it were taken along. A pattern is about to say which.
            if all.iter().any(|c| c.local == n && c.path.len() > p.path.len() && c.path.iter().zip(p.path).all(|(a, b)| a.0 == b.0)) {
                return p;
            }
            // Something that is never used can still be mentioned.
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
                if let Some((_, p)) = self.lent.iter().rev().find(|x| x.0 == n) {
                    return *p;
                }
                if let Some(l) = self.places[n as usize] {
                    return Place::of(l);
                }
                if self.env.checked.locals[n as usize].in_closure_or_0 == self.me {
                    // Only in code that nothing gets to.
                    return Place::of(self.declare(n));
                }
                Place { local: n | 1 << 31, path: &[] }
            }
            EK::Static(c) => {
                let p = ty.ptr(konst(c).ast.mutable);
                let l = self.local(p, e.span);
                self.set(Place::of(l), Rv::Use(Val::Con(Con::AddressOfStatic(c), p)), e.span);
                Place::of(l).deref(ty)
            }
            EK::Field(a, i) => self.raw_place(a).field(i, ty),
            EK::Deref(a) => {
                if is_place(a) { self.raw_place(a).deref(ty) } else { self.held(a).deref(ty) }
            }
            EK::DerefByTrait(m, a) => {
                let t = self.ty(a.ty);
                let r = self.borrow(m, a);
                let l = self.local(ty.refer(m), e.span);
                let tr = if m { t_deref_mut() } else { t_deref() };
                self.step(Step::Call(Place::of(l), Callee::Fn(trait_(tr).fns[0].1, list(&[t]), None), keep_all(vec![r])), e.span);
                Place::of(l).deref(ty)
            }
            EK::Index(a, i) => {
                let of = self.place(a);
                let i = self.known_index(i);
                self.step(Step::CheckIndex { index: i, list: of }, e.span);
                of.to(Pj::CheckedIndex(i), ty)
            }
            EK::IndexByTrait(m, a, i) => {
                let (t, u) = (self.ty(a.ty), self.ty(i.ty));
                let r = self.borrow(m, a);
                let i = self.value(i);
                let l = self.local(ty.refer(m), e.span);
                let tr = if m { t_index_mut() } else { t_index() };
                self.step(Step::Call(Place::of(l), Callee::Fn(trait_(tr).fns[0].1, list(&[t, u]), None), keep_all(vec![r, i])), e.span);
                Place::of(l).deref(ty)
            }
            _ => self.held(e),
        }
    }
    /// An index in a local that nothing changes.
    fn known_index(&mut self, i: E<'a>) -> Loc {
        let v = self.value(i);
        let l = self.local(Ty::usize(), i.span);
        self.set(Place::of(l), Rv::Use(v), i.span);
        l
    }
    /// A value in a place of its own, for as long as the statement.
    fn held(&mut self, e: E<'a>) -> Place {
        if is_place(e) {
            return self.place(e);
        }
        let ty = self.ty(e.ty);
        Place::of(self.temp(e, ty))
    }
    /// A reference to this, as an argument.
    fn borrow(&mut self, m: bool, e: E<'a>) -> Val {
        let ty = self.ty(e.ty);
        let p = self.held(e);
        let l = self.local(ty.refer(m), e.span);
        self.set(Place::of(l), Rv::Ref(m, p), e.span);
        Val::Move(Place::of(l))
    }

    // ---- Values ----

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
        self.make(Place::of(l), e);
        self.take(Place::of(l), ty)
    }
    /// Several values, in order. What comes later can change what the earlier ones were made
    /// from, or leave before all of them are used.
    fn values(&mut self, all: &[E<'a>]) -> Vec<Val> {
        let mut out = vec![];
        let calm = all.iter().rposition(|e| !simple(e)).unwrap_or(0);
        for (i, e) in all.iter().enumerate() {
            let v = self.value(e);
            // What was found by calling something may be borrowed from what the call is about to change.
            // And what is read through a reference is read before what comes earlier is there to be changed.
            let through = matches!(v, Val::Copy(p) if p.path.iter().any(|x| x.0 == Pj::Deref)) && all[..i].iter().any(|e| matches!(*self.ty(e.ty), Kind::Ref(true, _)));
            out.push(if i < calm || !simple(e) || through { self.kept(v, e) } else { v });
        }
        out
    }
    fn kept(&mut self, v: Val, e: E<'a>) -> Val {
        let (Val::Copy(p) | Val::Move(p)) = v else { return v };
        let ty = self.ty(e.ty);
        let own = p.path.is_empty() && self.vars[p.local as usize].name.is_none() && p.local as usize > 0 && !is_place(e);
        let drops = may_drop(self.cx, &mut self.copies, ty);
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
            self.nowhere();
        }
    }
    fn place_ty(&self, p: Place) -> Ty {
        p.path.last().map_or(self.vars[p.local as usize].ty, |l| l.1)
    }
    /// For its effects only.
    fn run(&mut self, e: E<'a>) {
        match e.kind {
            // A place that is only named isn't looked at.
            _ if is_place(e) => {
                self.place(e);
            }
            EK::Assign(..) | EK::AssignOp(..) | EK::Block(..) | EK::If(..) | EK::Loop(..) | EK::Match(..) | EK::LabeledBlock(..) | EK::Return(_) | EK::Break(..) | EK::Continue(_) => {
                let t = self.ty(e.ty);
                self.temp(e, t);
            }
            _ => {
                self.held(e);
            }
        }
    }
    /// Works out something and puts it in a place where nothing is yet.
    fn make(&mut self, to: Place, e: E<'a>) {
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
                let f = Callee::Fn(op_fn(op), list(&[t, u]), None);
                if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                    let x = self.borrow(false, a);
                    let y = self.borrow(false, b);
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
                let v = if simple(a) && simple(b) { v } else { self.kept(v, b) };
                let p = self.place(a);
                let t = self.ty(a.ty);
                if may_drop(self.cx, &mut self.copies, t) {
                    // The old value goes only when the new one is there.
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
                    let v = if simple(a) && simple(b) { v } else { self.kept(v, b) };
                    let p = self.place(a);
                    self.set(p, Rv::Bin(op, keep([Val::Copy(p), v]), t, u), at);
                } else {
                    let x = self.borrow(true, a);
                    let y = self.value(b);
                    let l = self.local(Ty::unit(), at);
                    self.call(Place::of(l), Callee::Fn(trait_(op_trait(op, true)).fns[0].1, list(&[t, u]), None), vec![x, y], at);
                }
                self.unit(to, at);
            }
            EK::Ref(m, a) => {
                if (!m || matches!(a.kind, EK::Array([]))) && !is_place(a) && self.keeps(a) {
                    let body = build_kept(self.env, self.cx, self.me, a);
                    return self.set(to, Rv::Use(Val::Con(Con::AddressOfUnnamedConst(keep(body)), ty)), at);
                }
                let p = self.held(a);
                self.set(to, Rv::Ref(m, p), at);
            }
            EK::RawRef(m, a) => {
                let p = self.held(a);
                self.set(to, Rv::Raw(m, p), at);
            }
            EK::Call(f, args) => {
                let t = self.ty(f.ty);
                match *t {
                    Kind::FnDef(n, targs) => {
                        let said = if let EK::Fn(said) = f.kind { said } else {
                            self.run(f);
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
                        let g = if args.iter().all(|a| simple(a)) { g } else { self.kept(g, f) };
                        let v = self.values(args);
                        self.call(to, Callee::Ptr(g, t), v, at);
                    }
                }
            }
            EK::CallByTrait(f, args) => {
                let t = self.ty(f.ty);
                // A reference to a function that can be called while it's lent is lent on.
                let (by, x) = match *t {
                    Kind::Ref(m, u) => {
                        let u = self.ty(u);
                        let k = calls(self.cx, u).min(if m { FnTrait::FnMut } else { FnTrait::Fn });
                        let p = self.held(f).deref(u);
                        let l = self.local(u.refer(k == FnTrait::FnMut), at);
                        self.set(Place::of(l), Rv::Ref(k == FnTrait::FnMut, p), at);
                        (Callee::ByTraitOfFirstArg(k, u), Val::Move(Place::of(l)))
                    }
                    _ => match calls(self.cx, t) {
                        FnTrait::FnOnce => {
                            let now = args.iter().all(|a| simple(a));
                            let v = match (&*t, &f.kind) {
                                // Nobody knows how large it is, so it can't be put aside. Its box can.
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
                        k => (Callee::ByTraitOfFirstArg(k, t), self.borrow(k == FnTrait::FnMut, f)),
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
                let base = base.map(|b| self.held(b));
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
                // What the condition binds is there for the first part only.
                let vars = std::mem::replace(&mut self.var_scope, self.scopes.len());
                self.scopes.push(Scope { ends: vec![] });
                let depth = self.scopes.len();
                    self.cond(c, yes, no);
                // Of several `let`s, the first ones can have bound something already.
                let ends = self.scopes[depth - 1].ends.clone();
                self.at = no;
                self.finish(ends, at);
                let else_ = self.at;
                self.at = yes;
                self.apart(|s| s.make(to, a));
                self.pop();
                debug_assert_eq!(self.scopes.len(), depth - 1);
                self.goto(on);
                self.var_scope = vars;
                self.at = else_;
                match b {
                    Some(b) => self.apart(|s| s.make(to, b)),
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
                self.apart(|s| s.make(Place::of(l), a));
                self.goto(again);
                self.exits.pop();
                self.at = out;
            }
            EK::LabeledBlock(id, a) => {
                let out = self.block();
                self.exits.push(Exit { id, depth: self.scopes.len(), to, out, again: None });
                self.apart(|s| s.make(to, a));
                self.goto(out);
                self.exits.pop();
                self.at = out;
            }
            EK::Break(id, v) => {
                let Some(x) = self.exits.iter().rfind(|x| x.id == id) else { return };
                let (depth, dest, out) = (x.depth, x.to, x.out);
                match v {
                    Some(v) => self.make(dest, v),
                    None => self.unit(dest, at),
                }
                self.leave(depth, at);
                self.goto(out);
                self.nowhere();
            }
            EK::Continue(id) => {
                let Some(x) = self.exits.iter().rfind(|x| x.id == id) else { return };
                let (depth, again) = (x.depth, x.again.unwrap());
                self.leave(depth, at);
                self.goto(again);
                self.nowhere();
            }
            EK::Return(v) => {
                match v {
                    Some(v) => self.make(Place::of(Body::RETURNED), v),
                    None => self.unit(Place::of(Body::RETURNED), at),
                }
                self.leave(0, at);
                self.end(End::Return);
                self.nowhere();
            }
            EK::Closure(n) => {
                let mut v = vec![];
                for c in self.env.captures[n as usize].clone() {
                    let own = self.places[c.local as usize];
                    let from = match own {
                        _ if self.lent.iter().any(|x| x.0 == c.local) => {
                            let p = self.lent.iter().rev().find(|x| x.0 == c.local).unwrap().1;
                            Place { local: p.local, path: keep_all([p.path, c.path].concat()) }
                        }
                        Some(l) => Place { local: l, path: c.path },
                        None if self.env.checked.locals[c.local as usize].in_closure_or_0 == self.me => Place { local: self.declare(c.local), path: c.path },
                        None => self.found(Place { local: c.local | 1 << 31, path: c.path }),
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
            // It's of that type already.
            EK::Cast(a) if self.ty(a.ty) == ty && !matches!(*ty, Kind::Ptr(..)) => self.make(to, a),
            EK::Cast(a) => {
                let t = self.ty(a.ty);
                let v = self.value(a);
                self.set(to, Rv::Cast(v, t, ty), at);
            }
            EK::OfWrittenType(a, said) => {
                let l = self.local(ty, at);
                self.written_types_with_lives.push((l, said));
                self.make(Place::of(l), a);
                let v = self.take(Place::of(l), ty);
                self.set(to, Rv::Use(v), at);
            }
            EK::NeverEnds(a) => {
                self.run(a);
                self.end(End::Never);
                self.nowhere();
            }
            EK::Unsize(a) => {
                let t = self.ty(a.ty);
                let v = self.value(a);
                self.set(to, Rv::Unsize(v, t, ty), at);
            }
            EK::AddressOfFn(a) => {
                let t = self.ty(a.ty);
                self.run(a);
                self.set(to, Rv::FnPtr(t, ty), at);
            }
            EK::Contract(..) => self.unit(to, at),
            EK::Error => {
                self.end(End::Never);
                self.nowhere();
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
    /// Whether this can be worked out while compiling and stay in the program for good.
    /// Whether there is something in this that can change while others look at it, such as a `Cell`.
    fn changes(&mut self, e: E<'a>) -> bool {
        match e.kind {
            EK::Tuple(l) | EK::Array(l) => l.iter().any(|a| self.changes(a)),
            EK::Adt(_, _, l, None) => l.iter().any(|a| self.changes(a.1)),
            EK::Call(f, l) if as_ctor_ty(self.cx.full(f.ty)) => l.iter().any(|a| self.changes(a)),
            EK::OfWrittenType(a, _) => self.changes(a),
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
                !may_drop(self.cx, &mut self.copies, t) && is_frozen(self.cx, t, 0)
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

    // ---- Statements ----

    fn declare(&mut self, n: u32) -> Loc {
        let it = &self.env.checked.locals[n as usize];
        let ty = self.ty(it.ty);
        self.vars.push(Var { ty, name: Some(it.name), mutable: it.mutable, span: it.span });
        let l = self.vars.len() as Loc - 1;
        self.places[n as usize] = Some(l);
        l
    }
    fn scoped(&mut self, all: &[St<'a>], last: Option<E<'a>>, to: Place, at: Span) {
        let (vars, temps) = (self.var_scope, self.temp_scope);
        self.scopes.push(Scope { ends: vec![] });
        self.var_scope = self.scopes.len() - 1;
        for s in all {
            let extended = self.extended.len();
            self.scopes.push(Scope { ends: vec![] });
            self.temp_scope = self.scopes.len() - 1;
            match *s {
                St::Expr(e) => self.run(e),
                St::Let(p, init, els, said, span) => self.let_(p, init, els, said, span),
            }
            self.pop();
            self.temp_scope = temps;
            self.extended.truncate(extended);
        }
        match last {
            Some(e) => {
                // In Rust before 2024, what the last expression works with outlives the variables here.
                if module(self.env.checked.module).rust {
                    self.make(to, e);
                } else {
                    let v = self.var_scope;
                    self.scopes.push(Scope { ends: vec![] });
                    self.temp_scope = self.scopes.len() - 1;
                    self.make(to, e);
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
            bound(p, &mut |n, _| {
                let l = self.declare(n);
                self.ends(self.var_scope, l);
            });
            if let (PK::Bind { local: n, .. }, Some(t)) = (p.kind, said) {
                self.written_types_with_lives.push((self.places[n as usize].unwrap(), t));
            }
            return;
        };
        self.extend(e, binds_by_ref(p));
        if let PK::Bind { local: n, by_ref: None, sub: None } = p.kind {
            // The value goes right where the variable is.
            let l = self.declare(n);
            self.places[n as usize] = None;
            self.written_types_with_lives.extend(said.map(|t| (l, t)));
            self.make(Place::of(l), e);
            self.places[n as usize] = Some(l);
            return self.ends(self.var_scope, l);
        }
        if let (PK::Wild, None) = (p.kind, said) {
            // Nothing is taken, so it's gone at the end of the statement.
            self.run(e);
            return;
        }
        let from = self.held(e);
        self.written_types_of_patterns.extend(said.map(|t| (from, t)));
        match els {
            None => self.bind(from, p, None),
            Some(x) => {
                let (no, on) = (self.block(), self.block());
                self.bind(from, p, Some(no));
                self.goto(on);
                self.at = no;
                let l = self.local(Ty::never(), span);
                // Nothing that the pattern would bind is there yet.
                let was = std::mem::take(&mut self.scopes[self.var_scope].ends);
                let mut names = vec![];
                bound(p, &mut |n, _| names.push(n));
                let mine: Vec<Loc> = names.iter().filter_map(|n| self.places[*n as usize]).collect();
                self.scopes[self.var_scope].ends = was.iter().copied().filter(|x| !mine.contains(&x.0)).collect();
                // What was only needed for the value is gone before the other way begins.
                let temps = std::mem::take(&mut self.scopes[self.temp_scope].ends);
                self.finish(temps.clone(), span);
                self.apart(|s| s.make(Place::of(l), x));
                self.end(End::Never);
                self.scopes[self.temp_scope].ends = temps;
                self.scopes[self.var_scope].ends = was;
                self.at = on;
            }
        }
    }
    /// What `let x = &f();` refers to lasts as long as `x`.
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
            // A reference that is lent on, or a list seen as a slice.
            EK::Deref(a) => self.extend(a, false),
            _ => {}
        }
    }
    fn extend_place(&mut self, mut e: E<'a>) {
        loop {
            self.extended.push(e);
            match e.kind {
                EK::Field(a, _) | EK::Index(a, _) | EK::Deref(a) | EK::Ref(_, a) | EK::DerefByTrait(_, a) | EK::IndexByTrait(_, a, _) | EK::Unsize(a) => e = a,
                _ => return,
            }
        }
    }

    // ---- Conditions and patterns ----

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
                let from = self.held(x);
                self.bind(from, p, Some(no));
                self.goto(yes);
                self.nowhere();
            }
            _ => {
                let mut v = Val::Con(Con::int(0), Ty::bool());
                self.apart(|s| {
                    v = s.value(e);
                    // What it's read from can be gone when the temporaries are.
                    if let (true, Val::Copy(p)) = (is_place(e) || matches!(e.kind, EK::Field(..)), v) {
                        let l = s.local(Ty::bool(), e.span);
                        s.set(Place::of(l), Rv::Use(Val::Copy(p)), e.span);
                        v = Val::Copy(Place::of(l));
                    }
                });
                self.temp_value(v, yes, no);
                self.nowhere();
            }
        }
    }
    /// Binds the names in a pattern. If it doesn't fit, goes there, or it has to fit.
    fn bind(&mut self, from: Place, p: Pt<'a>, none: Option<Blk>) {
        let on = self.block();
        let mut t = Tree { arms: vec![Some(on)], guards: vec![None], none, hidden: false, span: p.span, seen: 0, known: vec![] };
        let mut names = vec![];
        bound(p, &mut |n, _| if !names.contains(&n) { names.push(n) });
        for n in &names {
            self.declare(*n);
        }
        self.tree(&mut t, vec![Case { tests: vec![(from, p)], binds: vec![], arm: 0 }]);
        self.at = on;
        for n in names {
            let l = self.places[n as usize].unwrap();
            self.ends(self.var_scope, l);
        }
    }
    fn matching(&mut self, to: Place, x: E<'a>, arms: &[Arm<'a>], at: Span) {
        let from = self.held(x);
        if arms.is_empty() {
            self.end(End::Never);
            return self.nowhere();
        }
        let on = self.block();
        for a in arms {
            bound(a.pat, &mut |n, _| if self.places[n as usize].is_none() { self.declare(n); });
        }
        let mut t = Tree {
            arms: vec![None; arms.len()], guards: arms.iter().map(|a| a.guard).collect(),
            none: None, hidden: false, span: at, seen: 0, known: vec![],
        };
        let cases = arms.iter().enumerate().map(|(i, a)| Case { tests: vec![(from, a.pat)], binds: vec![], arm: i }).collect();
        self.tree(&mut t, cases);
        for (a, b) in arms.iter().zip(t.arms) {
            let Some(b) = b else { continue };
            self.at = b;
            let vars = self.var_scope;
            self.scopes.push(Scope { ends: vec![] });
            self.var_scope = self.scopes.len() - 1;
            let mut names = vec![];
            bound(a.pat, &mut |n, _| if !names.contains(&n) { names.push(n) });
            for n in names {
                let l = self.places[n as usize].unwrap();
                self.ends(self.var_scope, l);
            }
            self.apart(|s| s.make(to, a.body));
            self.pop();
            self.var_scope = vars;
            self.goto(on);
        }
        self.at = on;
    }
    /// Test what is left of the first case, and go on with those that can still fit.
    fn tree(&mut self, t: &mut Tree<'a>, mut cases: Vec<Case<'a>>) {
        t.seen += 1;
        if t.seen > 60_000 {
            error(t.span, "these patterns are too much to work out");
            return;
        }
        let Some(first) = cases.first_mut() else {
            match t.none {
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
        self.open(first);
        let Some(&(p, pat)) = first.tests.first() else {
            let c = cases.remove(0);
            return self.fits(t, c, cases);
        };
        if let PK::Or(_) = pat.kind {
            let c = cases.remove(0);
            return self.tree(t, spread(c, 0).chain(cases).collect());
        }
        // Everything else that tests the same place is looked at together with it.
        let mut i = 0;
        while i < cases.len() {
            self.open(&mut cases[i]);
            match cases[i].tests.iter().position(|x| p.starts_with(x.0) && matches!(x.1.kind, PK::Or(_))) {
                Some(k) => {
                    let c = cases.remove(i);
                    let more: Vec<Case<'a>> = spread(c, k).collect();
                    cases.splice(i..i, more);
                }
                None => i += 1,
            }
        }
        let test = self.test(pat);
        let known = t.known.len();
        if !matches!(test, Test::Range(..)) {
            t.known.push((p, false, vec![]));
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
                    self.tree(t, left);
                }
                let other = self.block();
                self.at = other;
                if named.len() < adt(a).variants.len() {
                    let left = cases.iter().filter(|c| !c.tests.iter().any(|x| x.0 == p)).cloned().collect();
                    self.tree(t, left);
                } else {
                    self.end(End::Never);
                }
                self.at = from;
                self.end(End::Switch(Val::Copy(Place::of(d)), Ty::int(Int::Isize), keep_all(to), other));
            }
            Test::Range(len, lo, hi) => self.numbers(t, cases, p, pat, len, lo, hi),
            Test::Same(e) => {
                let ok = self.local(Ty::bool(), pat.span);
                self.equal(ok, p, e);
                let (yes, no) = (self.block(), self.block());
                self.temp_value(Val::Copy(Place::of(ok)), yes, no);
                let same = |x: &Pt<'a>| matches!(x.kind, PK::Is(f) if same_con(e, f));
                self.at = yes;
                let left = cases.iter().filter_map(|c| {
                    let mut c = c.clone();
                    // Two different texts are never the same.
                    if c.tests.iter().any(|x| x.0 == p && !same(&x.1) && matches!((x.1.kind, e.kind), (PK::Is(Ex { kind: EK::Str(_), .. }), EK::Str(_)))) {
                        return None;
                    }
                    c.tests.retain(|x| x.0 != p || !same(&x.1));
                    Some(c)
                }).collect();
                self.tree(t, left);
                self.at = no;
                let left = cases.iter().filter(|c| !c.tests.iter().any(|x| x.0 == p && same(&x.1))).cloned().collect();
                self.tree(t, left);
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
                self.tree(t, yes);
                self.at = no;
                cases.remove(0);
                self.tree(t, cases);
            }
        }
        t.known.truncate(known);
    }
    /// Numbers, or how many there are of something.
    #[allow(clippy::too_many_arguments)]
    fn numbers(&mut self, t: &mut Tree<'a>, cases: Vec<Case<'a>>, p: Place, pat: Pt<'a>, len: bool, lo: i128, hi: i128) {
        let ty = if len { Ty::usize() } else { self.ty(pat.ty) };
        let known = t.known.iter().rposition(|k| k.0 == p && k.1 == len && !k.2.is_empty());
        let rest: Rest = known.map_or_else(|| whole(ty), |k| t.known[k].2.clone());
        let v = if len {
            let l = self.local(ty, pat.span);
            self.set(Place::of(l), Rv::Len(p), pat.span);
            Val::Copy(Place::of(l))
        } else {
            Val::Copy(p)
        };
        // Single numbers all go in one step.
        let mut single: Vec<i128> = vec![];
        if lo == hi {
            for c in &cases {
                for (q, x) in &c.tests {
                    if *q == p {
                        if let Test::Range(_, a, b) = self.test(x) {
                            if a == b && !single.contains(&a) {
                                single.push(a);
                            }
                        }
                    }
                }
            }
        }
        let ranges: Vec<(i128, i128)> = if lo == hi { single.iter().map(|v| (*v, *v)).collect() } else { vec![(lo, hi)] };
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
            let inside = cut(&rest, *lo, *hi, true);
            if inside.is_empty() {
                self.end(End::Never);
                continue;
            }
            t.known.push((p, len, inside));
            self.tree(t, left);
            t.known.truncate(depth);
        }
        let other = self.block();
        self.at = other;
        let mut out = rest.clone();
        for (lo, hi) in &ranges {
            out = cut(&out, *lo, *hi, false);
        }
        if out.is_empty() {
            self.end(End::Never);
        } else {
            let left: Vec<Case<'a>> = cases
                .iter()
                .filter(|c| {
                    !c.tests.iter().any(|(q, x)| {
                        let Test::Range(_, a, b) = (if *q == p { self.test(x) } else { return false }) else { return false };
                        ranges.iter().any(|(lo, hi)| *lo <= a && b <= *hi) || cut(&out, a, b, true).is_empty()
                    })
                })
                .cloned()
                .collect();
            t.known.push((p, len, out));
            self.tree(t, left);
            t.known.truncate(depth);
        }
        self.at = from;
        if lo == hi {
            return self.end(End::Switch(v, ty, keep_all(to), other));
        }
        // Inside the range means not below it and not above it.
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
    /// It fits. Bind its names, and if it has a condition, go on with the others when that fails.
    fn fits(&mut self, t: &mut Tree<'a>, mut c: Case<'a>, others: Vec<Case<'a>>) {
        let guard = t.guards[c.arm];
        c.binds.iter_mut().for_each(|b| b.2 = with_least(t, b.2));
        let lent = self.lent.len();
        for (n, how, p, span) in &c.binds {
            let l = Place::of(self.places[*n as usize].unwrap());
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
                self.lent.push((*n, r.deref(v.ty)));
                continue;
            }
            let v = match how {
                Some(m) => Rv::Ref(*m, *p),
                None if copies => Rv::Use(Val::Copy(*p)),
                None => Rv::Use(Val::Move(*p)),
            };
            self.set(l, v, *span);
        }
        let to = *t.arms[c.arm].get_or_insert_with(|| {
            self.blocks.push(Block { steps: vec![], end: End::Never, span: Span(0) });
            self.blocks.len() as Blk - 1
        });
        let Some(g) = guard else { return self.goto(to) };
        // Where to go on was found out before the condition, and a copy was made before it too, so it can't change what those are from.
        let held = Place::of(self.local(Ty::unit(), g.span));
        self.unit(held, g.span);
        let on: Vec<Place> = t.known.iter().map(|k| k.0).chain(c.binds.iter().filter(|b| b.1.is_none()).map(|b| b.2)).collect();
        for p in &on {
            self.step(Step::KeepFixed { place: *p, while_used: held.local }, g.span);
        }
        let (yes, no) = (self.block(), self.block());
        self.cond(g, yes, no);
        self.lent.truncate(lent);
        for b in [no, yes] {
            self.at = b;
            // Here all of that is counted on, and so is the way there.
            for p in &on {
                self.step(Step::KeepFixed { place: *p, while_used: held.local }, g.span);
            }
        }
        for (n, how, p, span) in &c.binds {
            let l = Place::of(self.places[*n as usize].unwrap());
            let v = self.vars[l.local as usize];
            let copies = self.copies(v.ty);
            if how.is_none() && (!copies || v.mutable) {
                self.set(l, Rv::Use(if copies { Val::Copy(*p) } else { Val::Move(*p) }), *span);
            }
        }
        self.goto(to);
        self.at = no;
        for (n, _, _, span) in &c.binds {
            self.step(Step::Dead(self.places[*n as usize].unwrap()), *span);
        }
        self.tree(t, others);
    }
    /// Takes apart what always fits, so that only tests are left.
    fn open(&mut self, c: &mut Case<'a>) {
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
                    let more: Vec<(Place, Pt<'a>)> = l.iter().map(|(n, q)| ({ let t = self.ty(q.ty); self.found(base.field(*n, t)) }, *q)).collect();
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
            PK::Is(e) => match self.number(e) {
                Some(v) => {
                    let v = in_order(self.ty(p.ty), v);
                    Test::Range(false, v, v)
                }
                None => Test::Same(e),
            },
            PK::Range { from: a, to: b, with_end: closed } => {
                let t = self.ty(p.ty);
                let all = whole(t);
                let (a, b) = (a.map(|a| in_order(t, a)), b.map(|b| in_order(t, b)));
                let hi = b.map_or(all.last().unwrap().1, |b| if closed { b } else { b - 1 });
                Test::Range(false, a.unwrap_or(all[0].0), hi)
            }
            PK::FloatRange { from: a, to: b, with_end: closed } => Test::Float(a, b, closed),
            PK::Slice(a, rest, b) => {
                let n = (a.len() + b.len()) as i128;
                Test::Range(true, n, if rest.is_some() { u64::MAX as i128 } else { n })
            }
            _ => unreachable!(),
        }
    }
    /// The number that a constant in a pattern is, if it is one.
    fn number(&mut self, e: E<'a>) -> Option<i128> {
        match e.kind {
            EK::IntCharOrBool(v) => Some(v),
            EK::Neg(a) => self.number(a).map(|v| -v),
            EK::Block([], Some(a)) => self.number(a),
            EK::Const(c, args, _) if matches!(*self.ty(e.ty), Kind::Int(_) | Kind::Char | Kind::Bool) => {
                // One that takes more work is compared while the program runs.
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
            let more: Vec<(Place, Pt<'a>)> = l.iter().map(|(n, q)| ({ let t = self.ty(q.ty); self.found(base.field(*n, t)) }, *q)).collect();
            c.tests.splice(i..=i, more);
        }
        Some(c)
    }
    /// The case when the number is in this range. A test that is sure then is gone.
    fn with_range(&mut self, c: &Case<'a>, p: Place, lo: i128, hi: i128) -> Option<Case<'a>> {
        let mut c = c.clone();
        let mut i = 0;
        while i < c.tests.len() {
            let (q, x) = c.tests[i];
            if q != p {
                i += 1;
                continue;
            }
            let Test::Range(len, a, b) = self.test(x) else {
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
    /// Whether what is there is the same as a constant.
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
        // A text can be behind the reference that the pattern went through.
        let (x, y, t) = if *t == Kind::Str {
            (r(self, p, t), Val::Copy(Place::of(hold)), t)
        } else {
            (r(self, p, t), r(self, Place::of(hold), vt), t)
        };
        let f = trait_(t_eq()).fns[0].1;
        self.step(Step::Call(Place::of(ok), Callee::Fn(f, list(&[t, t]), None), keep_all(vec![x, y])), at);
    }
}
/// The place, where each part of a list says how many there are at least. Only from that it can be seen that the first and the
/// last one aren't the same.
fn with_least(t: &Tree, p: Place) -> Place {
    let mut out = Place::of(p.local);
    for (i, (pj, ty)) in p.path.iter().enumerate() {
        let list = Place { local: p.local, path: &p.path[..i] };
        let least = || t.known.iter().rev().find(|k| k.1 && k.0 == list).and_then(|k| k.2.first()).map_or(0, |r| r.0 as u64);
        out = out.to(match *pj {
            Pj::Nth { at, .. } => Pj::Nth { at, len_at_least: least() },
            Pj::NthLastOfSlice { at_from_1, .. } => Pj::NthLastOfSlice { at_from_1, len_at_least: least() },
            pj => pj,
        }, *ty);
    }
    out
}
/// A case for each side of a `|`.
fn spread<'a>(c: Case<'a>, at: usize) -> impl Iterator<Item = Case<'a>> {
    let (p, pat) = c.tests[at];
    let PK::Or(all) = pat.kind else { unreachable!() };
    all.iter().map(move |q| {
        let mut c = c.clone();
        c.tests[at] = (p, q);
        c
    })
}
/// The numbers of `u128` don't fit in ours, so while they're compared the lowest stands for 0. Done
/// twice, it's the number itself again.
fn in_order(t: Ty, v: i128) -> i128 {
    if *t == Kind::Int(Int::U128) { v ^ i128::MIN } else { v }
}
fn whole(t: Ty) -> Rest {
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
/// What of these is inside a range, or outside of it.
fn cut(r: &Rest, lo: i128, hi: i128, inside: bool) -> Rest {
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
/// Everything that a pattern binds.
pub fn bound(p: &Pat, f: &mut dyn FnMut(u32, Option<bool>)) {
    match p.kind {
        PK::Bind { local: n, by_ref: how, sub } => {
            f(n, how);
            sub.iter().for_each(|s| bound(s, f));
        }
        PK::Deref(q) => bound(q, f),
        PK::Fields(_, l) => l.iter().for_each(|q| bound(q.1, f)),
        PK::Slice(a, rest, b) => a.iter().chain(rest.flatten()).chain(b).for_each(|q| bound(q, f)),
        PK::Or(l) => l.iter().for_each(|q| bound(q, f)),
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
/// Nothing in it can change through a shared reference.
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
/// The method that an operator is.
pub fn op_fn(op: BinOp) -> u32 {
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

/// Leaves out what nothing gets to, and joins blocks that only follow each other.
pub fn prune(b: &mut Body) {
    let n = b.blocks.len();
    let mut from = vec![0u32; n];
    let mut order = vec![];
    let mut todo = vec![0u32];
    let mut seen = vec![false; n];
    seen[0] = true;
    // An empty block that only goes on is skipped.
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
    // Join a block with the only one that leads to it.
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
