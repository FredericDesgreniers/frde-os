use super::{made_for_numbers, small::OF_THE_BROWSER};
use crate::util::*;

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Does {
    Nothing,
    Reads,
    MayStop,
    Changes,
}
pub type Var = u32;
type Strength = u8;
pub const WHOLE: Strength = 20;
pub const MEMBER: Strength = 18;
pub const PREFIX: Strength = 15;

// WHY: no name of a program begins with this sign, so nothing of one can be taken for it.
pub const COPIER: &str = "$copy_";
#[derive(Clone, Copy, PartialEq, Debug)]
enum Use {
    Value(Strength),
    Part(Sym),
    Behind,
    BehindToChange,
}
#[derive(Clone, Debug)]
enum Bit {
    Text(String),
    Var(Var, Use),
    Function(Box<Inner>),
}
// WHY: its variables are numbered together with those around it, so that what it uses of them is simply that variable.
#[derive(Clone, Debug)]
struct Inner {
    owner: Owner,
    params: Vec<Var>,
    steps: Vec<St>,
    is_async: bool,
}
type Owner = u32;
const THE_FUNCTION_ITSELF: Owner = u32::MAX;
#[derive(Clone, Debug)]
enum Is {
    Other,
    // WHY: nobody else has it, so it needn't be copied.
    Mine,
    CopyOfItsOnlyVar,
    Parts(Vec<(Sym, Ex)>),
}
#[derive(Clone, Debug)]
pub struct Ex {
    bits: Vec<Bit>,
    strength: Strength,
    pub does: Does,
    is: Is,
    is_never_null: bool,
}
impl Ex {
    pub fn text(s: impl Into<String>, strength: Strength) -> Ex {
        Ex { bits: vec![Bit::Text(s.into())], strength, does: Does::Nothing, is: Is::Other, is_never_null: false }
    }
    pub fn var(v: Var) -> Ex {
        Ex::bit(Bit::Var(v, Use::Value(0)), Does::Nothing)
    }
    fn bit(b: Bit, does: Does) -> Ex {
        Ex { bits: vec![b], strength: WHOLE, does, is: Is::Other, is_never_null: false }
    }
    pub fn does(mut self, d: Does) -> Ex {
        self.does = self.does.or(d);
        self
    }
    pub fn never_null(mut self) -> Ex {
        self.is_never_null = true;
        self
    }
    pub fn mine(mut self) -> Ex {
        self.is = Is::Mine;
        self
    }
    pub fn is_var(&self) -> Option<Var> {
        if let [Bit::Var(v, Use::Value(_))] = self.bits[..] { Some(v) } else { None }
    }
    pub fn is_text(&self) -> Option<&str> {
        if let [Bit::Text(t)] = &self.bits[..] { Some(t) } else { None }
    }
    fn is_in_brackets(&self) -> bool {
        let mut deep = 0;
        let mut all = self.bits.iter().flat_map(|b| if let Bit::Text(t) = b { t.as_str() } else { "v" }.chars()).peekable();
        if all.peek() != Some(&'(') {
            return false;
        }
        while let Some(c) = all.next() {
            deep += (c == '(') as i32 - (c == ')') as i32;
            if deep == 0 {
                return all.peek().is_none();
            }
        }
        false
    }
    fn without_ends(&self, before: usize, after: usize, strength: Strength) -> Ex {
        let mut bits = self.bits.clone();
        if let Some(Bit::Text(t)) = bits.first_mut() {
            t.drain(..before);
        }
        if let Some(Bit::Text(t)) = bits.last_mut() {
            t.truncate(t.len() - after);
        }
        bits.retain(|b| !matches!(b, Bit::Text(t) if t.is_empty()));
        Ex { bits, strength, does: self.does, is: Is::Other, is_never_null: false }
    }
    fn wrapped(mut self, at_least: Strength) -> Ex {
        if let [Bit::Var(_, Use::Value(s))] = &mut self.bits[..] {
            *s = (*s).max(at_least);
        } else if self.strength < at_least {
            self.bits.insert(0, Bit::Text("(".into()));
            self.bits.push(Bit::Text(")".into()));
            self.strength = WHOLE;
        }
        self
    }
    fn add(&mut self, o: Ex) {
        self.does = self.does.or(o.does);
        for b in o.bits {
            if let (Some(Bit::Text(t)), Bit::Text(u)) = (self.bits.last_mut(), &b) {
                t.push_str(u);
                continue;
            }
            self.bits.push(b);
        }
    }
    // WHY: each `{}` is one of the parts, with how strongly it has to hold together there.
    pub fn of(form: &str, strength: Strength, parts: Vec<(Ex, Strength)>) -> Ex {
        let mut out = Ex { bits: vec![], strength, does: Does::Nothing, is: Is::Other, is_never_null: false };
        let mut parts = parts.into_iter();
        for (i, t) in form.split("{}").enumerate() {
            if i > 0 {
                let (e, s) = parts.next().unwrap();
                out.add(e.wrapped(s));
            }
            if !t.is_empty() {
                out.add(Ex::text(t, WHOLE));
            }
        }
        out
    }
    fn list(before: &str, parts: Vec<Ex>, after: &str) -> Ex {
        let form = format!("{before}{}{after}", vec!["{}"; parts.len()].join(", "));
        Ex::of(&form, WHOLE, parts.into_iter().map(|p| (p, 1)).collect())
    }
    pub fn call(f: &str, parts: Vec<Ex>, does: Does) -> Ex {
        Ex::list(&format!("{f}("), parts, ")").does(does)
    }
    pub fn array(parts: Vec<Ex>) -> Ex {
        const MOST: usize = 8;
        let is = if parts.len() <= MOST { Is::Parts(parts.iter().enumerate().map(|(i, p)| (sym(&i.to_string()), p.clone())).collect()) } else { Is::Mine };
        Ex { is, ..Ex::list("[", parts, "]") }
    }
    pub fn cell(x: Ex) -> Ex {
        Ex::array(vec![x])
    }
    pub fn object(parts: Vec<(String, Ex)>) -> Ex {
        let is = Is::Parts(parts.iter().map(|(n, p)| (sym(n), p.clone())).collect());
        let form = parts.iter().map(|p| format!("{}: {{}}", p.0)).collect::<Vec<_>>().join(", ");
        // WHY: a line that begins with it would be a block, and only what asks for a part of it can be a line.
        Ex { is, ..Ex::of(&format!("{{ {form} }}"), MEMBER - 1, parts.into_iter().map(|p| (p.1, 1)).collect()) }
    }
    pub fn pointer(object: Ex, key: Ex, with: Option<Ex>) -> Ex {
        let parts: Vec<Ex> = [Some(object), Some(key), with].into_iter().flatten().collect();
        let is = Is::Parts(["o", "k", "w"].iter().zip(&parts).map(|(n, p)| (sym(n), p.clone())).collect());
        Ex { is, ..Ex::list("new P(", parts, ")") }
    }
    pub fn copy_with(copier: &str, x: Ex) -> Ex {
        if !matches!(x.is, Is::Other) {
            return x;
        }
        Ex { is: Is::CopyOfItsOnlyVar, ..Ex::call(copier, vec![x], Does::Reads) }
    }
    pub fn two(op: &str, strength: Strength, a: Ex, b: Ex) -> Ex {
        Ex::of(&format!("{{}} {op} {{}}"), strength, vec![(a, strength), (b, strength + 1)])
    }
    fn part(&self, name: Sym) -> Option<Ex> {
        let Is::Parts(all) = &self.is else { return None };
        let rest_does_nothing = all.iter().all(|p| p.0 == name || p.1.does < Does::MayStop);
        all.iter().find(|p| p.0 == name && rest_does_nothing).map(|p| p.1.clone())
    }
    fn just_named(self, name: Sym) -> Ex {
        if let Some(p) = self.part(name) {
            return p;
        }
        if let Some(v) = self.is_var() {
            return Ex::bit(Bit::Var(v, Use::Part(name)), Does::Nothing);
        }
        Ex::of(&named(name), WHOLE, vec![(self, MEMBER)])
    }
    pub fn member(self, name: &str) -> Ex {
        self.just_named(sym(name)).does(Does::Reads)
    }
    // WHY: a pointer itself never changes, so its parts can be read whenever.
    pub fn of_pointer(self, name: &str) -> Ex {
        self.just_named(sym(name))
    }
    pub fn at(self, i: Ex) -> Ex {
        match i.is_text() {
            Some(t) if t.bytes().all(|c| c.is_ascii_digit()) => self.member(t),
            _ => Ex::of("{}[{}]", WHOLE, vec![(self, MEMBER), (i, 0)]).does(Does::Reads),
        }
    }
    fn in_object(object: Ex, key: Ex, to_change: bool) -> Ex {
        let name = key.is_text().and_then(|t| t.strip_prefix('"')?.strip_suffix('"')).map(sym);
        match name {
            Some(n) if to_change => Ex::of(&named(n), WHOLE, vec![(object, MEMBER)]).does(Does::Reads),
            Some(n) => object.member(n.str()),
            None if to_change => Ex::of("{}[{}]", WHOLE, vec![(object, MEMBER), (key, 0)]).does(Does::Reads),
            None => object.at(key),
        }
    }
    pub fn behind(self, to_change: bool) -> Ex {
        if let (Some(o), Some(k)) = (self.part(sym("o")), self.part(sym("k"))) {
            return Ex::in_object(o, k, to_change);
        }
        match self.is_var() {
            Some(v) => Ex::bit(Bit::Var(v, if to_change { Use::BehindToChange } else { Use::Behind }), Does::Reads),
            None if self.is_text().is_some_and(is_name) => {
                let n = self.is_text().unwrap();
                Ex::text(format!("{n}.o[{n}.k]"), WHOLE).does(Does::Reads)
            }
            None => Ex::call("at", vec![self], Does::Reads),
        }
    }
    fn each_var(&self, f: &mut dyn FnMut(Var)) {
        for b in &self.bits {
            match b {
                Bit::Var(v, _) => f(*v),
                Bit::Function(i) => see_each_ex(&i.steps, &mut |x| x.each_var(f)),
                Bit::Text(_) => {}
            }
        }
    }
    fn each_use(&self, f: &mut dyn FnMut(Var, Use)) {
        for b in &self.bits {
            match b {
                Bit::Var(v, u) => f(*v, *u),
                Bit::Function(i) => see_each_ex(&i.steps, &mut |x| x.each_use(f)),
                Bit::Text(_) => {}
            }
        }
    }
    fn has(&self, v: Var) -> bool {
        let mut has = false;
        self.each_var(&mut |w| has |= w == v);
        has
    }
    // WHY: the parts of a variable are set one after the other, so none of them may be made from one that is new by then.
    fn needs_a_part_that_is_set_before(&self, v: Var) -> bool {
        let Is::Parts(parts) = &self.is else { return false };
        parts.iter().enumerate().any(|(i, (_, x))| {
            let is_new = |n: &Sym| parts[..i].iter().any(|(m, x)| m == n && !matches!(x.bits[..], [Bit::Var(w, Use::Part(o))] if w == v && o == *n));
            x.functions().next().is_some() && x.has(v) || x.bits.iter().any(|b| match b {
                Bit::Var(w, Use::Part(n)) => *w == v && is_new(n),
                Bit::Var(w, _) => *w == v && i > 0,
                _ => false,
            })
        })
    }
    fn functions(&self) -> impl Iterator<Item = &Inner> {
        self.bits.iter().filter_map(|b| if let Bit::Function(i) = b { Some(&**i) } else { None })
    }
    fn has_a_function(&self) -> bool {
        self.functions().next().is_some()
    }
    fn with_functions(mut self, f: &dyn std::ops::Fn(Vec<St>) -> Vec<St>) -> Ex {
        if !self.has_a_function() {
            return self;
        }
        for b in &mut self.bits {
            if let Bit::Function(i) = b {
                i.steps = f(std::mem::take(&mut i.steps));
            }
        }
        if let Is::Parts(all) = self.is {
            self.is = Is::Parts(all.into_iter().map(|(n, p)| (n, p.with_functions(f))).collect());
        }
        self
    }
    // WHY: what was more than a variable when someone looked behind it can be just one by now.
    fn look_behind_vars(&mut self) {
        let mut i = 1;
        while i + 1 < self.bits.len() {
            if let [Bit::Text(a), Bit::Var(_, u), Bit::Text(b)] = &mut self.bits[i - 1..i + 2] {
                let before = a.strip_suffix("at(").map(|s| s.len());
                if let (Some(n), Use::Value(_), true) = (before, *u, b.starts_with(')')) {
                    if !a[..n].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
                        a.truncate(n);
                        b.remove(0);
                        *u = Use::Behind;
                    }
                }
            }
            i += 1;
        }
        for i in 1..self.bits.len() {
            if let [Bit::Var(_, u), Bit::Text(t)] = &mut self.bits[i - 1..i + 1] {
                if let (Use::Value(_), Some((name, n))) = (*u, part_at_the_start(t)) {
                    *u = Use::Part(name);
                    t.drain(..n);
                }
            }
        }
        self.bits.retain(|b| !matches!(b, Bit::Text(t) if t.is_empty()));
    }
}
fn part_at_the_start(t: &str) -> Option<(Sym, usize)> {
    if let Some(r) = t.strip_prefix('[') {
        let n = r.find(']').filter(|n| *n > 0 && r[..*n].bytes().all(|c| c.is_ascii_digit()))?;
        return Some((sym(&r[..n]), n + 2));
    }
    let r = t.strip_prefix('.')?;
    let n = r.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).unwrap_or(r.len());
    if n == 0 || r[n..].starts_with('(') { None } else { Some((sym(&r[..n]), n + 1)) }
}
fn is_name(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') && !t.starts_with(|c: char| c.is_ascii_digit())
}
fn named(name: Sym) -> String {
    let n = name.str();
    if n.starts_with(|c: char| c.is_ascii_digit()) { format!("{{}}[{n}]") } else { format!("{{}}.{n}") }
}
impl Does {
    fn or(self, o: Does) -> Does {
        if o > self { o } else { self }
    }
}

pub type Label = u32;
#[derive(Clone, Debug)]
pub enum St {
    Set(Var, Ex),
    Put(Ex, Ex),
    Do(Ex),
    Call(Option<Var>, String, Vec<Ex>),
    Return(Option<Ex>),
    If(Ex, Vec<St>, Vec<St>),
    Choose(Label, Ex, Vec<(Vec<String>, Vec<St>)>, Vec<St>),
    Loop(Label, Vec<St>),
    Block(Label, Vec<St>),
    Break(Label),
    Continue(Label),
    Never,
}

pub enum Goes {
    To(u32),
    If(Ex, u32, u32),
    Choose(Ex, Vec<(String, u32)>, u32),
    Return,
    Never,
}
pub struct Flow {
    pub steps: Vec<Vec<St>>,
    pub goes: Vec<Goes>,
    pub returns: Option<Ex>,
}
struct Order<'a> {
    flow: &'a mut Flow,
    // WHY: 0 is what is never reached, so the first has 1.
    nth: Vec<u32>,
    entries: Vec<u32>,
    loops: Vec<Option<Vec<bool>>>,
    after: Vec<Vec<u32>>,
    children: Vec<Vec<u32>>,
}
impl Goes {
    fn each(&self) -> Vec<u32> {
        match self {
            Goes::To(b) => vec![*b],
            Goes::If(_, a, b) => vec![*a, *b],
            Goes::Choose(_, l, d) => l.iter().map(|x| x.1).chain([*d]).collect(),
            Goes::Return | Goes::Never => vec![],
        }
    }
}
const FIRST_LABEL_OF_A_CHOICE: u32 = 1 << 30;
const LABEL_BEHIND: u32 = 1 << 29;
pub fn in_order(mut flow: Flow) -> Vec<St> {
    let n = flow.goes.len();
    let (mut done, mut order) = (vec![false; n], vec![]);
    let mut todo = vec![(0u32, flow.goes[0].each())];
    done[0] = true;
    while let Some((b, rest)) = todo.last_mut() {
        match rest.pop() {
            Some(c) if !done[c as usize] => {
                done[c as usize] = true;
                todo.push((c, flow.goes[c as usize].each()));
            }
            Some(_) => {}
            None => {
                order.push(*b);
                todo.pop();
            }
        }
    }
    order.reverse();
    let mut nth = vec![0; n];
    order.iter().enumerate().for_each(|(i, b)| nth[*b as usize] = i as u32 + 1);
    let mut from: Vec<Vec<u32>> = vec![vec![]; n];
    order.iter().for_each(|b| flow.goes[*b as usize].each().iter().for_each(|c| from[*c as usize].push(*b)));
    let mut above: Vec<Option<u32>> = vec![None; n];
    above[0] = Some(0);
    let mut changed = true;
    while changed {
        changed = false;
        for b in &order[1..] {
            let mut new: Option<u32> = None;
            for p in from[*b as usize].iter().filter(|p| above[**p as usize].is_some()) {
                new = Some(match new {
                    None => *p,
                    Some(mut x) => {
                        let mut y = *p;
                        while x != y {
                            while nth[x as usize] > nth[y as usize] { x = above[x as usize].unwrap(); }
                            while nth[y as usize] > nth[x as usize] { y = above[y as usize].unwrap(); }
                        }
                        x
                    }
                });
            }
            if above[*b as usize] != new {
                above[*b as usize] = new;
                changed = true;
            }
        }
    }
    let mut loops: Vec<Option<Vec<bool>>> = vec![None; n];
    let mut entries = vec![0; n];
    for b in &order {
        for c in flow.goes[*b as usize].each() {
            if nth[c as usize] > nth[*b as usize] {
                entries[c as usize] += 1;
                continue;
            }
            let inside = loops[c as usize].get_or_insert_with(|| {
                let mut l = vec![false; n];
                l[c as usize] = true;
                l
            });
            let mut todo = vec![*b];
            while let Some(b) = todo.pop() {
                if !std::mem::replace(&mut inside[b as usize], true) {
                    todo.extend(from[b as usize].iter().copied());
                }
            }
        }
    }
    let (mut after, mut children) = (vec![vec![]; n], vec![vec![]; n]);
    for b in &order[1..] {
        let up = above[*b as usize].unwrap();
        let outermost = order.iter().find(|h| loops[**h as usize].as_ref().is_some_and(|l| l[up as usize] && !l[*b as usize]));
        match outermost {
            Some(h) => after[*h as usize].push(*b),
            None => children[up as usize].push(*b),
        }
    }
    let mut o = Order { flow: &mut flow, nth, entries, loops, after, children };
    o.all_from(0)
}
impl Order<'_> {
    fn all_from(&mut self, b: u32) -> Vec<St> {
        let at = b as usize;
        let mut list = std::mem::take(&mut self.flow.steps[at]);
        let goes = std::mem::replace(&mut self.flow.goes[at], Goes::Never);
        let end = self.end(b, goes);
        list.extend(end);
        for c in std::mem::take(&mut self.children[at]) {
            if self.entries[c as usize] > 1 {
                list = vec![St::Block(c + LABEL_BEHIND, list)];
                list.extend(self.all_from(c));
            }
        }
        if self.loops[at].is_some() {
            list = vec![St::Loop(b, list)];
            for c in std::mem::take(&mut self.after[at]) {
                list = vec![St::Block(c + LABEL_BEHIND, list)];
                list.extend(self.all_from(c));
            }
        }
        list
    }
    fn end(&mut self, b: u32, goes: Goes) -> Vec<St> {
        match goes {
            Goes::To(c) => self.to(b, c),
            Goes::If(x, c, d) => {
                let (c, d) = (self.to(b, c), self.to(b, d));
                vec![St::If(x, c, d)]
            }
            Goes::Choose(x, l, d) => {
                let mut cases: Vec<(Vec<String>, Vec<St>)> = vec![];
                let mut to: Vec<u32> = vec![];
                for (n, c) in l {
                    match to.iter().position(|t| *t == c) {
                        Some(i) => cases[i].0.push(n),
                        None => {
                            to.push(c);
                            cases.push((vec![n], vec![]));
                        }
                    }
                }
                for (c, k) in to.iter().zip(&mut cases) {
                    k.1 = self.to(b, *c);
                }
                let d = self.to(b, d);
                vec![St::Choose(b + FIRST_LABEL_OF_A_CHOICE, x, cases, d)]
            }
            Goes::Return => vec![St::Return(self.flow.returns.clone())],
            Goes::Never => vec![St::Never],
        }
    }
    fn to(&mut self, from: u32, b: u32) -> Vec<St> {
        let at = b as usize;
        if self.nth[at] <= self.nth[from as usize] {
            return vec![St::Continue(b)];
        }
        if self.flow.steps[at].is_empty() && self.entries[at] > 1 {
            match self.flow.goes[at] {
                Goes::Return => return vec![St::Return(self.flow.returns.clone())],
                Goes::Never if self.children[at].is_empty() => return vec![St::Never],
                _ => {}
            }
        }
        let is_behind_a_loop = self.after.iter().any(|l| l.contains(&b));
        if self.entries[at] > 1 || is_behind_a_loop { vec![St::Break(b + LABEL_BEHIND)] } else { self.all_from(b) }
    }
}

fn goes_on(l: &[St]) -> bool {
    match l.last() {
        None => true,
        Some(St::Return(_) | St::Break(_) | St::Continue(_) | St::Never) => false,
        Some(St::If(_, a, b)) => goes_on(a) || goes_on(b),
        Some(St::Loop(at, l)) => jumps_to(l, *at),
        Some(St::Block(at, l)) => goes_on(l) || jumps_to(l, *at),
        Some(St::Choose(at, _, l, d)) => goes_on(d) || jumps_to(d, *at) || l.iter().any(|x| goes_on(&x.1) || jumps_to(&x.1, *at)),
        Some(St::Set(..) | St::Put(..) | St::Do(_) | St::Call(..)) => true,
    }
}
fn jumps_to(l: &[St], to: Label) -> bool {
    l.iter().any(|s| match s {
        St::Break(b) => *b == to,
        St::If(_, a, b) => jumps_to(a, to) || jumps_to(b, to),
        St::Loop(_, l) | St::Block(_, l) => jumps_to(l, to),
        St::Choose(_, _, l, d) => jumps_to(d, to) || l.iter().any(|x| jumps_to(&x.1, to)),
        _ => false,
    })
}
#[derive(Clone, Copy, PartialEq)]
enum Jump {
    Out(Label),
    Again(Label),
}
fn shorter(l: Vec<St>, end_is_like: &[Jump]) -> Vec<St> {
    let mut out: Vec<St> = vec![];
    let n = l.len();
    for (i, s) in l.into_iter().enumerate() {
        if !out.is_empty() && !goes_on(&out) {
            break;
        }
        let last = i + 1 == n;
        let like: &[Jump] = if last { end_is_like } else { &[] };
        let and = |j: Jump| like.iter().copied().chain([j]).collect::<Vec<_>>();
        match s {
            St::Break(b) if like.contains(&Jump::Out(b)) => {}
            St::Continue(b) if like.contains(&Jump::Again(b)) => {}
            St::If(x, a, b) => {
                let (a, b) = (shorter(a, like), shorter(b, like));
                let never = |l: &[St]| matches!(l, [St::Never]);
                match (goes_on(&a), goes_on(&b)) {
                    _ if x.is_text() == Some("true") || never(&b) && x.does < Does::MayStop => out.extend(a),
                    _ if x.is_text() == Some("false") || never(&a) && x.does < Does::MayStop => out.extend(b),
                    _ if a.is_empty() && b.is_empty() => out.push(St::Do(x)),
                    (false, _) if !b.is_empty() => {
                        out.push(St::If(x, a, vec![]));
                        out.extend(b);
                    }
                    (_, false) if !a.is_empty() => {
                        out.push(St::If(not(x), b, vec![]));
                        out.extend(a);
                    }
                    _ if a.is_empty() => out.push(St::If(not(x), b, vec![])),
                    _ => out.push(St::If(x, a, b)),
                }
            }
            St::Choose(at, x, l, d) if x.does < Does::MayStop && !jumps_to(&d, at) && l.iter().all(|w| are_same(&w.1, &d)) => {
                out.extend(shorter(d, like));
            }
            St::Choose(at, x, l, d) => {
                let like = and(Jump::Out(at));
                let mut l: Vec<_> = l.into_iter().map(|(n, l)| (n, shorter(l, &like))).collect();
                let mut d = shorter(d, &like);
                if let (true, [St::Never]) = (l.len() > 1, &d[..]) {
                    d = l.pop().unwrap().1;
                }
                if d.is_empty() {
                    l.retain(|c| !c.1.is_empty());
                }
                out.push(St::Choose(at, x, l, d));
            }
            St::Loop(at, l) => {
                let l = instead(l, &|b| if like.contains(&Jump::Out(b)) { at } else { b });
                out.push(St::Loop(at, shorter(l, &[Jump::Again(at)])));
            }
            St::Block(at, l) => {
                let l = shorter(rest_as_the_other_way(l, at), &and(Jump::Out(at)));
                if jumps_to(&l, at) { out.push(St::Block(at, l)) } else { out.extend(l) }
            }
            St::Return(Some(x)) => {
                let x = match (x.is_var(), out.pop()) {
                    (Some(v), Some(St::Set(w, y))) if v == w => y,
                    (_, before) => { out.extend(before); x }
                };
                out.push(St::Return(Some(x)));
            }
            s => out.push(s),
        }
    }
    out
}
fn are_same(a: &[St], b: &[St]) -> bool {
    a.len() == b.len() && a.iter().map(size).sum::<usize>() == b.iter().map(size).sum::<usize>() && format!("{a:?}") == format!("{b:?}")
}
// WHY: what comes after a way that leaves here is the other way, and without the jump both can become one value.
fn rest_as_the_other_way(mut l: Vec<St>, at: Label) -> Vec<St> {
    let leaves = |l: &[St]| matches!(l.last(), Some(St::Break(b)) if *b == at);
    let Some(i) = l.iter().position(|s| matches!(s, St::If(_, a, b) if leaves(a) || leaves(b))) else { return l };
    let rest = rest_as_the_other_way(l.split_off(i + 1), at);
    if rest.is_empty() {
        return l;
    }
    let Some(St::If(x, mut a, mut b)) = l.pop() else { unreachable!() };
    if goes_on(&b) && leaves(&a) { b.extend(rest) } else if goes_on(&a) && leaves(&b) { a.extend(rest) } else {
        l.push(St::If(x, a, b));
        l.extend(rest);
        return l;
    }
    l.push(St::If(x, a, b));
    l
}
fn instead(l: Vec<St>, f: &dyn std::ops::Fn(Label) -> Label) -> Vec<St> {
    l.into_iter().map(|s| match s {
        St::Break(b) => St::Break(f(b)),
        St::If(x, a, b) => St::If(x, instead(a, f), instead(b, f)),
        St::Loop(n, l) => St::Loop(n, instead(l, f)),
        St::Block(n, l) => St::Block(n, instead(l, f)),
        St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, instead(l, f))).collect(), instead(d, f)),
        s => s,
    }).collect()
}
fn not(x: Ex) -> Ex {
    if let (Some(Bit::Text(t)), PREFIX) = (x.bits.first(), x.strength) {
        if t.starts_with('!') {
            let x = x.without_ends(1, 0, PREFIX);
            return if x.is_in_brackets() { x.without_ends(1, 1, 1) } else { x };
        }
    }
    if x.strength == EQUAL {
        let mut x = x;
        let (mut deep, mut is_in_text) = (0, false);
        for b in &mut x.bits {
            let Bit::Text(t) = b else { continue };
            let mut at = None;
            for (i, c) in t.char_indices() {
                match c {
                    '"' => is_in_text = !is_in_text,
                    _ if is_in_text => {}
                    '(' | '[' | '{' => deep += 1,
                    ')' | ']' | '}' => deep -= 1,
                    '=' | '!' if deep == 0 && (t[i..].starts_with("=== ") || t[i..].starts_with("!== ")) => at = Some(i),
                    _ => {}
                }
            }
            if let Some(i) = at {
                let new = if t[i..].starts_with('=') { "!" } else { "=" };
                t.replace_range(i..i + 1, new);
                return x;
            }
        }
        return Ex::of("!{}", PREFIX, vec![(x, PREFIX)]);
    }
    Ex::of("!{}", PREFIX, vec![(x, PREFIX)])
}
pub const EQUAL: Strength = 8;
pub const COMPARE: Strength = 9;
pub const SHIFT: Strength = 10;
pub const PLUS: Strength = 11;
pub const TIMES: Strength = 12;
pub const BIT_AND: Strength = 7;
pub const BIT_XOR: Strength = 6;
pub const BIT_OR: Strength = 5;
pub const AND: Strength = 4;
pub const OR: Strength = 3;
const CHOICE: Strength = 2;

// WHY: `a && b` becomes blocks before it gets here, and this makes one value of it again.
fn joined(l: Vec<St>) -> Vec<St> {
    let mut out = l.into_iter().map(|s| match s {
        St::If(x, a, b) => {
            let (a, b) = (joined(a), joined(b));
            if let ([St::Set(v, p)], [St::Set(w, q)]) = (&a[..], &b[..]) {
                if v == w {
                    let (p, q) = (p.clone(), q.clone());
                    return St::Set(*v, chosen(x, p, q));
                }
            }
            if let ([St::If(_, _, d)], []) = (&a[..], &b[..]) {
                if d.is_empty() {
                    let Some(St::If(y, c, _)) = a.into_iter().next() else { unreachable!() };
                    return St::If(Ex::two("&&", AND, x, y), c, b);
                }
            }
            St::If(x, a, b)
        }
        St::Loop(n, l) => St::Loop(n, joined(l)),
        St::Block(n, l) => St::Block(n, joined(l)),
        St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, joined(l))).collect(), joined(d)),
        s => s,
    }).collect::<Vec<_>>();
    match &mut out[..] {
        [.., St::If(_, a, b), St::Return(Some(_))] if b.is_empty() && matches!(a[..], [St::Return(Some(_))]) => {
            let (Some(St::Return(Some(q))), Some(St::If(x, mut a, _))) = (out.pop(), out.pop()) else { unreachable!() };
            let Some(St::Return(Some(p))) = a.pop() else { unreachable!() };
            out.push(St::Return(Some(chosen(x, p, q))));
        }
        [.., St::If(_, a, b)] if matches!((&a[..], &b[..]), ([St::Return(Some(_))], [St::Return(Some(_))])) => {
            let Some(St::If(x, mut a, mut b)) = out.pop() else { unreachable!() };
            let (Some(St::Return(Some(p))), Some(St::Return(Some(q)))) = (a.pop(), b.pop()) else { unreachable!() };
            out.push(St::Return(Some(chosen(x, p, q))));
        }
        _ => {}
    }
    out
}
// WHY: what a loop goes through comes as something or nothing, and is asked which right after. Each way knows that already.
struct Known<'a> {
    uses: &'a [u32],
    is_shared: &'a [bool],
}
fn uses(l: &[St], v: Var) -> u32 {
    let mut n = 0;
    see_each_ex(l, &mut |x| x.each_var(&mut |w| n += (w == v) as u32));
    n
}
fn each_end<'a>(l: &'a mut Vec<St>, f: &mut dyn FnMut(&mut Vec<St>)) {
    match l.last_mut() {
        Some(St::If(_, a, b)) => { each_end(a, f); each_end(b, f); }
        _ => f(l),
    }
}
fn decided(x: &Ex, v: Var, is: &Ex) -> Option<bool> {
    if let [Bit::Var(w, Use::Value(_)), Bit::Text(t)] = &x.bits[..] {
        if *w == v && (t == " === null" || t == " !== null") && (is.is_never_null || is.is_text() == Some("null")) {
            return Some(is.is_never_null == (t == " !== null"));
        }
    }
    let is_literal = matches!(is.is_text(), Some(t) if is_literal(t));
    let mut others = false;
    x.each_var(&mut |w| others |= w != v);
    if !is_literal || others {
        return None;
    }
    match known(replaced(x, &[(v, is.clone())])).is_text() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    }
}
impl Known<'_> {
    fn is_own(&self, v: Var) -> bool {
        self.is_shared.get(v as usize) == Some(&false)
    }
    fn ends_with(l: &mut Vec<St>, v: Var) -> bool {
        let (mut all, mut any) = (true, false);
        each_end(l, &mut |l| match l.last() {
            Some(St::Set(w, _)) if *w == v => any = true,
            _ => all &= !goes_on(l),
        });
        all && any
    }
    fn all(&self, l: Vec<St>) -> Vec<St> {
        let mut out: Vec<St> = vec![];
        let mut rest = l.into_iter().map(|s| match s {
            St::If(x, a, b) => St::If(x, self.all(a), self.all(b)),
            St::Loop(n, l) => St::Loop(n, self.all(l)),
            St::Block(n, l) => St::Block(n, self.all(l)),
            St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, self.all(l))).collect(), self.all(d)),
            s => s,
        }).collect::<Vec<_>>().into_iter();
        while let Some(s) = rest.next() {
            match (out.pop(), s) {
                (Some(before @ St::If(..)), St::Set(to, x)) => {
                    let mut all = vec![before];
                    let v = x.is_var().filter(|v| *v != to && self.uses[*v as usize] == 1 && self.is_own(*v) && self.is_own(to));
                    if v.is_some_and(|v| Self::ends_with(&mut all, v)) {
                        each_end(&mut all, &mut |l| if let Some(St::Set(w, _)) = l.last_mut().filter(|s| matches!(s, St::Set(w, _) if Some(*w) == v)) { *w = to });
                        out.extend(all);
                    } else {
                        out.extend(all);
                        out.push(St::Set(to, x));
                    }
                }
                (Some(before @ St::If(..)), St::If(x, a, b)) => {
                    match self.asked_after(before, (x, a, b), rest.as_slice()) {
                        Ok(s) => out.push(s),
                        Err((before, (x, a, b))) => {
                            out.push(before);
                            out.push(St::If(x, a, b));
                        }
                    }
                }
                (Some(St::Block(at, l)), St::Return(x)) if x.as_ref().is_none_or(|x| x.does < Does::MayStop && x.bits.len() == 1 && !x.has_a_function()) => {
                    out.extend(returned(l, at, &x));
                    out.push(St::Return(x));
                }
                (before, s) => {
                    out.extend(before);
                    out.push(s);
                }
            }
        }
        out
    }
    fn asked_after(&self, before: St, (x, a, b): (Ex, Vec<St>, Vec<St>), rest: &[St]) -> Result<St, (St, (Ex, Vec<St>, Vec<St>))> {
        let mut v = None;
        x.each_var(&mut |w| v = Some(w));
        let Some(v) = v.filter(|v| self.is_own(*v)) else { return Err((before, (x, a, b))) };
        let mut all = vec![before];
        let (mut fits, mut times) = (Self::ends_with(&mut all, v), [0, 0]);
        each_end(&mut all, &mut |l| if let Some(St::Set(w, is)) = l.last() {
            match decided(&x, v, is).filter(|_| *w == v) {
                Some(is) => times[!is as usize] += 1,
                None => fits &= !goes_on(l),
            }
        });
        let is_a_jump = |l: &[St]| matches!(l, [] | [St::Break(_) | St::Continue(_) | St::Return(None)]);
        if !fits || times[0] > 1 && !is_a_jump(&a) || times[1] > 1 && !is_a_jump(&b) {
            return Err((all.pop().unwrap(), (x, a, b)));
        }
        let mut here = uses(&a, v) + uses(&b, v) + uses(rest, v);
        x.each_var(&mut |_| here += 1);
        let is_all = here == self.uses[v as usize];
        each_end(&mut all, &mut |l| {
            let Some(St::Set(w, is)) = l.last() else { return };
            let Some(is) = decided(&x, v, is).filter(|_| *w == v) else { return };
            let way = if is { &a } else { &b };
            if is_all && !goes_on(way) && uses(way, v) == 0 && !way.is_empty() {
                l.pop();
            }
            l.extend(way.iter().cloned());
        });
        Ok(all.pop().unwrap())
    }
}
fn returned(l: Vec<St>, at: Label, x: &Option<Ex>) -> Vec<St> {
    l.into_iter().map(|s| match s {
        St::Break(b) if b == at => St::Return(x.clone()),
        St::If(c, a, b) => St::If(c, returned(a, at, x), returned(b, at, x)),
        St::Loop(n, l) => St::Loop(n, returned(l, at, x)),
        St::Block(n, l) => St::Block(n, returned(l, at, x)),
        St::Choose(n, c, l, d) => St::Choose(n, c, l.into_iter().map(|(n, l)| (n, returned(l, at, x))).collect(), returned(d, at, x)),
        s => s,
    }).collect()
}
fn chosen(x: Ex, p: Ex, q: Ex) -> Ex {
    if let [Bit::Var(v, Use::Value(_)), Bit::Text(t)] = &x.bits[..] {
        let same = match t.as_str() { " === null" => Some((&p, &q)), " !== null" => Some((&q, &p)), _ => None };
        if let Some((_, it)) = same.filter(|(none, it)| none.is_text() == Some("null") && it.is_var() == Some(*v)) {
            return it.clone();
        }
    }
    match (p.is_text(), q.is_text()) {
        (Some("true"), Some("false")) => x,
        (_, Some("false")) => Ex::of("{} && {}", AND, vec![(x, AND), (p, AND)]),
        (Some("true"), _) => Ex::of("{} || {}", OR, vec![(x, OR), (q, OR)]),
        (Some("false"), Some("true")) => not(x),
        (Some("false"), _) => Ex::of("{} && {}", AND, vec![(not(x), AND), (q, AND)]),
        _ => Ex::of("{} ? {} : {}", CHOICE, vec![(x, CHOICE + 1), (p, 1), (q, 1)]),
    }
}

// WHY: a function inside runs later, and any number of times. So what it does with a variable that isn't its own counts as often.
const OFTEN: u32 = 2;
struct Count {
    sets: Vec<u32>,
    is_set_by_a_function_inside: Vec<bool>,
    uses: Vec<u32>,
    owners: Vec<Owner>,
    inside: Owner,
}
impl Count {
    fn new(vars: &[Called]) -> Count {
        Count::inside(vars.iter().map(|v| v.owner).collect(), THE_FUNCTION_ITSELF)
    }
    fn inside(owners: Vec<Owner>, inside: Owner) -> Count {
        Count { sets: vec![0; owners.len()], is_set_by_a_function_inside: vec![false; owners.len()], uses: vec![0; owners.len()], owners, inside }
    }
    fn times(&self, v: Var) -> u32 {
        if self.owners[v as usize] == self.inside { 1 } else { OFTEN }
    }
    fn is_set(&mut self, v: Var) {
        self.sets[v as usize] += self.times(v);
        self.is_set_by_a_function_inside[v as usize] |= self.owners[v as usize] != self.inside;
    }
    fn ex(&mut self, x: &Ex) {
        for b in &x.bits {
            match b {
                Bit::Var(v, _) => self.uses[*v as usize] += self.times(*v),
                Bit::Function(i) => {
                    let around = std::mem::replace(&mut self.inside, i.owner);
                    self.all(&i.steps);
                    self.inside = around;
                }
                Bit::Text(_) => {}
            }
        }
    }
    fn all(&mut self, l: &[St]) {
        for s in l {
            let mut x = |x: &Ex| self.ex(x);
            match s {
                St::Set(v, e) => {
                    x(e);
                    self.is_set(*v);
                }
                St::Do(e) => x(e),
                St::Put(p, e) => {
                    x(p);
                    x(e);
                }
                St::Call(v, _, args) => {
                    args.iter().for_each(x);
                    if let Some(v) = v {
                        self.is_set(*v);
                    }
                }
                St::Return(e) => e.iter().for_each(x),
                St::If(e, a, b) => {
                    x(e);
                    self.all(a);
                    self.all(b);
                }
                St::Choose(_, e, l, d) => {
                    x(e);
                    l.iter().for_each(|l| self.all(&l.1));
                    self.all(d);
                }
                St::Loop(_, l) | St::Block(_, l) => self.all(l),
                St::Break(_) | St::Continue(_) | St::Never => {}
            }
        }
    }
}
struct Waiting(Var, Ex);
fn may_swap(a: Does, b: Does) -> bool {
    a == Does::Nothing || b == Does::Nothing || a != Does::Changes && b != Does::Changes
}
// WHY: gives each variable something else, also inside of what a pointer or an object is made of.
fn mapped(x: &Ex, f: &dyn std::ops::Fn(Var, Use) -> Option<Ex>, inside: &dyn std::ops::Fn(Vec<St>) -> Vec<St>) -> Ex {
    if let [Bit::Var(v, Use::Value(s))] = x.bits[..] {
        return f(v, Use::Value(s)).map_or_else(|| x.clone(), |w| Ex { is_never_null: w.is_never_null || x.is_never_null, ..w.wrapped(s).does(x.does) });
    }
    if let [Bit::Var(v, u)] = x.bits[..] {
        return f(v, u).map_or_else(|| x.clone(), |w| Ex { is_never_null: x.is_never_null, ..w.does(x.does) });
    }
    if let (Is::CopyOfItsOnlyVar, [_, Bit::Var(v, u), Bit::Text(end)]) = (&x.is, &x.bits[..]) {
        if let Some(w) = f(*v, *u).filter(|w| end == ")" && !matches!(w.is, Is::Other)) {
            return Ex { is_never_null: w.is_never_null || x.is_never_null, ..w };
        }
    }
    let is = match &x.is {
        Is::Parts(all) => Is::Parts(all.iter().map(|(n, p)| (*n, mapped(p, f, inside))).collect()),
        i => i.clone(),
    };
    let mut e = Ex { bits: vec![], strength: x.strength, does: x.does, is, is_never_null: x.is_never_null };
    let mut without_copying = false;
    for (i, b) in x.bits.iter().enumerate() {
        let new = match b {
            Bit::Var(v, u) => f(*v, *u).map(|w| w.wrapped(if let Use::Value(s) = u { *s } else { MEMBER })),
            Bit::Text(t) if std::mem::take(&mut without_copying) => Some(Ex::text(&t[1..], WHOLE)),
            Bit::Text(_) => None,
            Bit::Function(i) => Some(Ex::bit(Bit::Function(Box::new(Inner { steps: inside(i.steps.clone()), params: i.params.clone(), ..**i })), Does::Nothing)),
        };
        let mut new = new.unwrap_or_else(|| Ex::bit(b.clone(), Does::Nothing));
        if let (false, Some(Bit::Text(before)), Some(Bit::Text(after))) = (matches!(new.is, Is::Other), e.bits.last_mut(), x.bits.get(i + 1)) {
            let copier = before.strip_suffix('(').map_or(before.len(), |b| b.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$').len());
            if before[copier..].starts_with(COPIER) && after.starts_with(')') {
                before.truncate(copier);
                without_copying = true;
            } else if &before[copier..] == "at(" && !before[..copier].ends_with('.') && after.starts_with(')') && new.part(sym("o")).is_some() && new.part(sym("k")).is_some() {
                before.truncate(copier);
                without_copying = true;
                new = new.behind(false);
            }
        }
        e.add(new);
    }
    e.look_behind_vars();
    for b in &mut e.bits {
        if let Bit::Text(t) = b {
            if t.contains("[0 + ") {
                *t = t.replace("[0 + ", "[");
            }
        }
    }
    e
}
fn used(w: &Ex, u: Use) -> Ex {
    match u {
        Use::Value(_) => w.clone(),
        Use::Part(n) => w.clone().just_named(n),
        u => w.clone().behind(u == Use::BehindToChange),
    }
}
fn replaced(x: &Ex, with: &[(Var, Ex)]) -> Ex {
    mapped(x, &|v, u| with.iter().find(|w| w.0 == v).map(|w| used(&w.1, u)), &|l| each_ex(l, &|x| replaced(&x, with)))
}
// WHY: a value that is used once moves to where it's used, unless something that it needs could be another by then.
fn put_in(xs: Vec<Ex>, waiting: &mut Vec<Waiting>, count: &Count) -> Vec<Ex> {
    let mut taken: Vec<(usize, Does)> = vec![];
    let to_place = xs.len() == 2;
    let bits: Vec<(&Bit, bool)> = xs.iter().enumerate().flat_map(|(n, x)| x.bits.iter().map(move |b| (b, to_place && n == 0 && x.bits.len() == 1))).collect();
    for (i, (b, is_all_of_a_place)) in bits.iter().enumerate().rev() {
        let Bit::Var(v, u) = b else { continue };
        let Some(k) = waiting.iter().position(|w| w.0 == *v) else { continue };
        let e = &waiting[k].1;
        let does = what_it_does(e, count);
        let before = &bits[..i];
        let done_before = what_calls_did(before);
        let reads_before = before.iter().any(|(b, all_of_a_place)| !all_of_a_place && match b {
            Bit::Text(t) => reads(t),
            Bit::Var(v, u) => !matches!(u, Use::Value(_)) || count.sets[*v as usize] > 1,
            Bit::Function(_) => false,
        });
        let maybe_not_at_all = before.iter().any(|b| matches!(b.0, Bit::Text(t) if [" && ", " || ", " ? "].iter().any(|s| t.contains(s))));
        let fits = match u {
            Use::Value(_) => true,
            Use::Part(n) => !is_all_of_a_place && (e.part(*n).is_some() || !matches!(e.is, Is::Parts(_))),
            Use::Behind => true,
            Use::BehindToChange => e.part(sym("k")).is_some(),
        };
        let is_free = (k + 1..waiting.len()).all(|j| may_swap(does, what_it_does(&waiting[j].1, count)) || taken.iter().any(|t| t.0 == j))
            && taken.iter().all(|t| t.0 > k || may_swap(does, t.1))
            && (does != Does::Changes || !reads_before && done_before == Does::Nothing)
            && (done_before != Does::Changes || does == Does::Nothing)
            && (does < Does::MayStop || !maybe_not_at_all);
        if fits && is_free {
            taken.push((k, does));
        }
    }
    if taken.is_empty() {
        return xs;
    }
    taken.sort_unstable_by_key(|t| std::cmp::Reverse(t.0));
    let with: Vec<(Var, Ex)> = taken.iter().map(|t| {
        let w = waiting.remove(t.0);
        (w.0, w.1)
    }).collect();
    xs.iter().map(|x| replaced(x, &with)).collect()
}
fn what_it_does(e: &Ex, count: &Count) -> Does {
    let mut does = e.does;
    e.each_var(&mut |v| if count.is_set_by_a_function_inside[v as usize] { does = does.or(Does::Reads) });
    does
}
// WHY: only what comes before a place in the text and is over by then can change what is read there. The text doesn't say what a function does,
// so all but those that every script shares may do anything.
fn what_calls_did(before: &[(&Bit, bool)]) -> Does {
    let of_a_call = |name: &str| {
        match name {
            "" | "P" | "low" | "as_i64" | "as_u64" => Does::Nothing,
            "at" | "first" | "offset" | "all_in" | "said" | "string_of" | "char_text" | "is_same_text" | "order" => Does::Reads,
            n if n.starts_with(COPIER) || made_for_numbers(n).is_some() => Does::MayStop,
            _ => Does::Changes,
        }
    };
    let mut did = Does::Nothing;
    let mut open: Vec<Does> = vec![];
    let mut waits_at: Vec<usize> = vec![];
    let mut name = String::new();
    let mut is_in_text = false;
    for (b, _) in before {
        let Bit::Text(t) = b else {
            name = "a value".into();
            continue;
        };
        for c in t.chars() {
            is_in_text ^= c == '"';
            if is_in_text || c == '"' {
                continue;
            }
            if c.is_ascii_alphanumeric() || "_$.".contains(c) {
                name.push(c);
                continue;
            }
            if c == ' ' && name == "await" {
                waits_at.push(open.len());
            } else if " ,)]}".contains(c) && waits_at.last() == Some(&open.len()) {
                waits_at.pop();
                did = Does::Changes;
            }
            match c {
                '(' | '[' | '{' => open.push(if c == '(' { of_a_call(&name) } else { Does::Nothing }),
                ')' | ']' | '}' => did = did.or(open.pop().unwrap_or(Does::Nothing)),
                _ => {}
            }
            name = if ")]".contains(c) { "a value".into() } else { String::new() };
        }
    }
    did
}
fn reads(t: &str) -> bool {
    let mut is_in_text = false;
    let mut before = 'v';
    for c in t.chars() {
        if c == '"' {
            is_in_text = !is_in_text;
        } else if !is_in_text && (c == '.' || c == '[' && (before.is_ascii_alphanumeric() || "_$)]".contains(before))) {
            return true;
        }
        before = c;
    }
    false
}
fn put_in_one(x: Ex, waiting: &mut Vec<Waiting>, count: &Count) -> Ex {
    put_in(vec![x], waiting, count).pop().unwrap()
}
fn all_out(waiting: &mut Vec<Waiting>, out: &mut Vec<St>) {
    out.extend(waiting.drain(..).map(|w| St::Set(w.0, w.1)));
}
fn put_together(l: Vec<St>, count: &Count, stays: &[bool]) -> Vec<St> {
    put_these_together(each_ex(l, &|x| x.with_functions(&|l| put_together(l, count, stays))), count, stays)
}
fn put_these_together(l: Vec<St>, count: &Count, stays: &[bool]) -> Vec<St> {
    let mut out = vec![];
    let mut waiting: Vec<Waiting> = vec![];
    for s in l {
        match s {
            St::Set(v, x) => {
                let x = put_in_one(x, &mut waiting, count);
                let at = v as usize;
                if x.is_var() == Some(v) {
                    continue;
                }
                if count.uses[at] == 0 {
                    if x.does >= Does::MayStop {
                        all_out(&mut waiting, &mut out);
                        out.push(St::Do(x));
                    }
                } else if count.sets[at] == 1 && count.uses[at] == 1 && !stays[at] {
                    waiting.push(Waiting(v, x));
                } else if x.does == Does::Nothing && waiting.iter().all(|w| !w.1.has(v) && !x.has(w.0)) {
                    out.push(St::Set(v, x));
                } else {
                    all_out(&mut waiting, &mut out);
                    out.push(St::Set(v, x));
                }
            }
            St::Do(x) => {
                let x = put_in_one(x, &mut waiting, count);
                all_out(&mut waiting, &mut out);
                if x.does >= Does::MayStop {
                    out.push(St::Do(x));
                }
            }
            St::Put(p, x) => {
                let mut both = put_in(vec![p, x], &mut waiting, count);
                all_out(&mut waiting, &mut out);
                let x = both.pop().unwrap();
                out.push(St::Put(both.pop().unwrap(), x));
            }
            St::Return(x) => {
                let x = x.map(|x| put_in_one(x, &mut waiting, count));
                all_out(&mut waiting, &mut out);
                out.push(St::Return(x));
            }
            St::If(x, a, b) => {
                let x = put_in_one(x, &mut waiting, count);
                all_out(&mut waiting, &mut out);
                out.push(St::If(x, put_these_together(a, count, stays), put_these_together(b, count, stays)));
            }
            St::Choose(n, x, l, d) => {
                let x = put_in_one(x, &mut waiting, count);
                all_out(&mut waiting, &mut out);
                out.push(St::Choose(n, x, l.into_iter().map(|(n, l)| (n, put_these_together(l, count, stays))).collect(), put_these_together(d, count, stays)));
            }
            St::Loop(n, l) => {
                all_out(&mut waiting, &mut out);
                out.push(St::Loop(n, put_these_together(l, count, stays)));
            }
            St::Block(n, l) => {
                all_out(&mut waiting, &mut out);
                out.push(St::Block(n, put_these_together(l, count, stays)));
            }
            St::Call(..) => unreachable!("calls are values by now"),
            s => {
                all_out(&mut waiting, &mut out);
                out.push(s);
            }
        }
    }
    all_out(&mut waiting, &mut out);
    out
}

pub struct Called {
    pub name: String,
    pub is_param: bool,
    pub owner: Owner,
}
impl Called {
    pub fn new(name: impl Into<String>) -> Called {
        Called { name: name.into(), is_param: false, owner: THE_FUNCTION_ITSELF }
    }
}
fn literal_or_other_name(l: &[St], count: &Count, vars: &[Called], out: &mut Vec<(Var, Ex)>) {
    let set_once = |v: Var| count.sets[v as usize] == !vars[v as usize].is_param as u32;
    for s in l {
        each_ex_of(s, &mut |x| x.functions().for_each(|i| literal_or_other_name(&i.steps, count, vars, out)));
        match s {
            St::Set(v, x) if set_once(*v) && x.does < Does::MayStop => {
                let is_same = match &x.bits[..] {
                    [Bit::Text(t)] => x.does == Does::Nothing && x.strength == WHOLE && (t.len() < 24 || count.uses[*v as usize] == 1) && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '"'),
                    [Bit::Var(w, Use::Value(_))] => set_once(*w) && w != v,
                    _ => false,
                };
                if is_same {
                    let mut x = x.clone();
                    if let Some(w) = x.is_var() {
                        if let Some(o) = out.iter().find(|o| o.0 == w) {
                            x = o.1.clone();
                        }
                    }
                    out.iter_mut().filter(|o| o.1.is_var() == Some(*v)).for_each(|o| o.1 = x.clone());
                    out.push((*v, x));
                }
            }
            St::If(_, a, b) => {
                literal_or_other_name(a, count, vars, out);
                literal_or_other_name(b, count, vars, out);
            }
            St::Loop(_, l) | St::Block(_, l) => literal_or_other_name(l, count, vars, out),
            St::Choose(_, _, l, d) => {
                l.iter().for_each(|l| literal_or_other_name(&l.1, count, vars, out));
                literal_or_other_name(d, count, vars, out);
            }
            _ => {}
        }
    }
}
fn each_ex(l: Vec<St>, f: &dyn std::ops::Fn(Ex) -> Ex) -> Vec<St> {
    l.into_iter().map(|s| match s {
        St::Set(v, x) => St::Set(v, f(x)),
        St::Do(x) => St::Do(f(x)),
        St::Put(p, x) => St::Put(f(p), f(x)),
        St::Call(v, n, args) => St::Call(v, n, args.into_iter().map(f).collect()),
        St::Return(x) => St::Return(x.map(f)),
        St::If(x, a, b) => St::If(f(x), each_ex(a, f), each_ex(b, f)),
        St::Choose(n, x, l, d) => St::Choose(n, f(x), l.into_iter().map(|(n, l)| (n, each_ex(l, f))).collect(), each_ex(d, f)),
        St::Loop(n, l) => St::Loop(n, each_ex(l, f)),
        St::Block(n, l) => St::Block(n, each_ex(l, f)),
        s => s,
    }).collect()
}
type Whole = i64;
fn literal(t: &str) -> Option<Whole> {
    t.parse().ok()
}
fn is_literal(t: &str) -> bool {
    t == "true" || t == "false" || t != "-0" && literal(t).is_some()
}
fn is_of_a_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_$.".contains(c)
}
fn deeper_or_not(c: char) -> i32 {
    match c { '(' | '[' | '{' => 1, ')' | ']' | '}' => -1, _ => 0 }
}
// WHY: a part of a choice can have another one in it.
fn choice(t: &str) -> Option<(&str, &str, &str)> {
    let mut deep = 0;
    let mut open: Vec<usize> = vec![];
    for (i, c) in t.char_indices() {
        deep += deeper_or_not(c);
        if deep == 0 && t[i..].starts_with(" ? ") {
            open.push(i);
        } else if deep == 0 && t[i..].starts_with(" : ") {
            let from = open.pop()?;
            if open.is_empty() {
                return Some((&t[..from], &t[from + 3..i], &t[i + 3..]));
            }
        }
    }
    None
}
fn in_the_first_brackets(t: &str) -> Option<(&str, &str)> {
    let mut deep = 0;
    if !t.starts_with('(') {
        return None;
    }
    let end = t.char_indices().find(|(_, c)| { deep += deeper_or_not(*c); deep == 0 })?.0;
    Some((&t[1..end], &t[end + 1..]))
}
fn who_calls_at_the_end(t: &str) -> Option<&str> {
    let mut deep = 0;
    let at = t.char_indices().rev().find(|(_, c)| { deep += deeper_or_not(*c); deep == 1 })?.0;
    let name = t[..at].trim_end_matches(is_of_a_name).len();
    Some(&t[name..at])
}
// WHY: which variant it is becomes a number, and is asked right after. Then it's enough to ask whether there is something.
fn is_there(x: &Ex) -> Option<Ex> {
    let [Bit::Text(a), .., Bit::Text(z)] = &x.bits[..] else { return None };
    let asks_if_same = z.contains(") === ");
    let (left, n) = z.rsplit_once(if asks_if_same { ") === " } else { ") !== " })?;
    let (left, choice) = left.rsplit_once(" === null ? ")?;
    let (none, some) = choice.split_once(" : ").filter(|(a, b)| is_literal(a) && is_literal(b))?;
    let mut only_the_choice = x.without_ends(0, n.len() + 5, WHOLE);
    let asks_more = |t: &str| [" && ", " || ", " ? "].iter().any(|o| t.contains(o));
    if asks_more(left) || x.bits[..x.bits.len() - 1].iter().any(|b| matches!(b, Bit::Text(t) if asks_more(t))) {
        return None;
    }
    if !only_the_choice.is_in_brackets() || !a.starts_with('(') || n != none && n != some {
        return None;
    }
    only_the_choice.bits.pop();
    let mut out = only_the_choice.without_ends(1, 0, EQUAL);
    out.add(Ex::text(format!("{left} {} null", if (n == none) == asks_if_same { "===" } else { "!==" }), WHOLE));
    Some(out)
}
impl Ex {
    fn seen_at_once(&self, nth: usize, from: usize) -> Option<Ex> {
        let (mut deep, mut is_in_text) = (0, false);
        for (i, b) in self.bits.iter().enumerate().skip(nth) {
            let Bit::Text(t) = b else { continue };
            for (k, c) in t.char_indices().skip_while(|c| i == nth && c.0 < from + "at(get_at".len()) {
                is_in_text ^= c == '"';
                if is_in_text { continue; }
                deep += (c == '(') as i32 - (c == ')') as i32;
                if deep > 0 || c != ')' { continue; }
                if !t[k + 1..].starts_with(')') { return None; }
                let mut x = Ex { is: Is::Other, ..self.clone() };
                if let Bit::Text(t) = &mut x.bits[i] { t.remove(k); }
                if let Bit::Text(t) = &mut x.bits[nth] { t.replace_range(from..from + "at(get_at(".len(), "see("); }
                return Some(x);
            }
        }
        None
    }
    fn is_one_call(&self) -> bool {
        let mut depth = 0;
        let all = self.bits.iter().filter_map(|b| if let Bit::Text(t) = b { Some(t.as_str()) } else { None }).collect::<String>();
        let end = all.char_indices().find(|&(_, c)| {
            depth += (c == '(') as i32 - (c == ')') as i32;
            c == ')' && depth == 0
        });
        end.is_some_and(|(i, _)| i + 1 == all.len()) && matches!(self.bits.last(), Some(Bit::Text(_)))
    }
}
// WHY: a part of a value only has to be something by itself for who hears when it changes, and most just look at it once.
fn part_at_once(x: &Ex) -> Option<Ex> {
    let Some(Bit::Text(t)) = x.bits.first() else { return None };
    let (is_seen, before) = (t.starts_with("see(field("), t.starts_with("get_at(field("));
    if !is_seen && !before || !x.is_one_call() {
        return None;
    }
    let mut out = if is_seen { x.without_ends("see(field(".len(), 0, WHOLE) } else { x.without_ends("get_at(field(".len(), 1, WHOLE) };
    let Some(Bit::Text(t)) = out.bits.first_mut() else { return None };
    t.insert_str(0, if is_seen { "at(at_part(" } else { "at_part(" });
    Some(out)
}
// WHY: a pointer to what is live right now is only there for whoever keeps it.
fn seen_without_a_pointer(mut l: Vec<St>, vars: &[Called]) -> Vec<St> {
    const POINTS: &str = "get_at(";
    let mut only_seen: Set<Var> = Set::default();
    each_set(&l, &mut |v, x| if matches!(x.bits.first(), Some(Bit::Text(t)) if t.starts_with(POINTS)) && x.is_one_call() { only_seen.insert(v); });
    only_seen.retain(|v| !vars[*v as usize].is_param);
    let mut times: Map<Var, u32> = Map::default();
    each_set(&l, &mut |v, _| *times.entry(v).or_default() += 1);
    only_seen.retain(|v| times[v] == 1);
    see_each_ex(&l, &mut |x| x.each_use(&mut |v, u| if u != Use::Behind { only_seen.remove(&v); }));
    if !only_seen.is_empty() {
        l = each_ex(l, &|x| without_a_pointer(&x, &only_seen));
        l = each_set_changed(l, &|v, x| if only_seen.contains(&v) {
            let mut x = Ex { is: Is::Other, ..x };
            let Some(Bit::Text(t)) = x.bits.first_mut() else { unreachable!() };
            t.replace_range(..POINTS.len(), "see(");
            x
        } else { x });
    }
    l
}
fn without_a_pointer(x: &Ex, those: &Set<Var>) -> Ex {
    mapped(x, &|v, _| those.contains(&v).then(|| Ex::var(v)), &|l| each_ex(l, &|x| without_a_pointer(&x, those)))
}
fn each_set_changed(l: Vec<St>, f: &dyn std::ops::Fn(Var, Ex) -> Ex) -> Vec<St> {
    also_inside(l, &|l| l.into_iter().map(|s| set_changed(s, f)).collect())
}
fn set_changed(s: St, f: &dyn std::ops::Fn(Var, Ex) -> Ex) -> St {
    let all = |l: Vec<St>| l.into_iter().map(|s| set_changed(s, f)).collect::<Vec<St>>();
    match s {
        St::Set(v, x) => St::Set(v, f(v, x)),
        St::If(x, a, b) => St::If(x, all(a), all(b)),
        St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, all(l))).collect(), all(d)),
        St::Loop(n, l) => St::Loop(n, all(l)),
        St::Block(n, l) => St::Block(n, all(l)),
        s => s,
    }
}
fn known(mut x: Ex) -> Ex {
    while let Some((i, from)) = x.bits.iter().enumerate().find_map(|(i, b)| if let Bit::Text(t) = b { Some((i, t.match_indices("at(get_at(").map(|m| m.0).find(|n| !t[..*n].ends_with(is_of_a_name))?)) } else { None }) {
        let Some(y) = x.seen_at_once(i, from) else { break };
        x = y;
    }
    if let Some(x) = part_at_once(&x) {
        return x;
    }
    if let Some(x) = is_there(&x) {
        return x;
    }
    if let (Some(Bit::Text(t)), PREFIX) = (x.bits.first(), x.strength) {
        if t.starts_with("!!") && !t.starts_with("!!(") || t == "!!" && x.bits.len() > 1 {
            return Ex { strength: PREFIX, ..x.without_ends(2, 0, PREFIX) };
        }
    }
    if x.strength == AND || x.strength == OR {
        let (first, last) = if x.strength == AND { ("true && ", " && true") } else { ("false || ", " || false") };
        if matches!(x.bits.first(), Some(Bit::Text(t)) if t.starts_with(first)) {
            return x.without_ends(first.len(), 0, x.strength);
        }
        if matches!(x.bits.last(), Some(Bit::Text(t)) if t.ends_with(last)) {
            return x.without_ends(0, last.len(), x.strength);
        }
    }
    let n = x.bits.len();
    for i in 1..n {
        let is_offset = i > 2 && matches!(&x.bits[i - 3..i - 1], [Bit::Text(a), Bit::Var(..)] if who_calls_at_the_end(a) == Some("offset"));
        if let [Bit::Text(a), _, Bit::Text(b)] = &mut x.bits[i - 1..(i + 2).min(n)] {
            let is_in_offset = |a: &str| who_calls_at_the_end(a.strip_suffix(", as_i64(")?).map(|f| f == "offset");
            if a.ends_with(", as_i64(") && (a.as_str() == ", as_i64(" && is_offset || is_in_offset(a) == Some(true)) && b.starts_with("))") {
                a.truncate(a.len() - "as_i64(".len());
                b.remove(0);
            }
        }
    }
    for b in &mut x.bits {
        if let Bit::Text(t) = b {
            while let Some(i) = t.match_indices("as_i64(1)").map(|m| m.0).find(|i| !t[..*i].ends_with(is_of_a_name)) {
                t.replace_range(i..i + "as_i64(1)".len(), "1");
            }
        }
    }
    let Some(t) = x.is_text() else { return x };
    let yes = |b: bool| Ex::text(if b { "true" } else { "false" }, WHOLE);
    if t == "!true" || t == "!false" {
        return yes(t == "!false");
    }
    if let Some((c, a, b)) = choice(t) {
        let c = ["<=", ">=", "<", ">"].iter().find_map(|o| Some((*o, c.split_once(&format!(" {o} "))?)));
        if let Some((o, (Some(n), Some(m)))) = c.map(|(o, (n, m))| (o, (literal(n), literal(m)))) {
            let is = match o { "<=" => n <= m, ">=" => n >= m, "<" => n < m, _ => n > m };
            let one = if is { a } else { b };
            return known(Ex::text(one, if is_name(one) { WHOLE } else { CHOICE }));
        }
    }
    if let Some((inside, after)) = in_the_first_brackets(t) {
        if let Some(("null === null", b, _)) = choice(inside).filter(|c| is_literal(c.1)) {
            return known(Ex::text(format!("{b}{after}"), x.strength));
        }
    }
    let is_fixed = |t: &str| is_literal(t) || t == "null" || t.strip_suffix('n').is_some_and(|t| t.trim_start_matches('-').bytes().all(|c| c.is_ascii_digit()));
    if let Some((a, b)) = t.split_once(" === ") {
        return if is_fixed(a) && is_fixed(b) { yes(a == b) } else { x };
    }
    let inside = |f: &str| t.strip_prefix(f)?.strip_suffix(')');
    if let Some((Some(i), Some((Some(n), _)))) = inside("index(").and_then(|t| t.split_once(", ")).map(|(i, r)| (literal(i), Some(r.split_once(", ").map_or((literal(r), ""), |(n, at)| (literal(n), at))))) {
        if i < n {
            return Ex::text("undefined", WHOLE);
        }
    }
    let small = |n: &Whole| (0..1 << 31).contains(n);
    if let Some(n) = ["as_i64(", "as_u64(", "low("].iter().find_map(|f| inside(f)).and_then(literal).filter(small) {
        return Ex::text(n.to_string(), WHOLE);
    }
    if let Some(n) = t.strip_suffix(" >>> 0").or(t.strip_suffix(" | 0")).and_then(literal).filter(small) {
        return Ex::text(n.to_string(), WHOLE);
    }
    x
}

// WHY: a pointer, an object or a cell of which nobody sees more than its parts needn't be there. Then its parts are just variables.
#[derive(Default)]
struct Apart {
    names: Map<Var, Vec<Sym>>,
    is_seen_whole: Set<Var>,
    into: Map<Var, Vec<(Sym, Ex)>>,
}
impl Apart {
    fn look_at(&mut self, l: &[St], vars: &[Called]) {
        for s in l {
            each_ex_of(s, &mut |x| x.functions().for_each(|i| self.look_at(&i.steps, vars)));
            let mut see = |x: &Ex, itself: Option<Var>| {
                for b in &x.bits {
                    match b {
                        Bit::Var(v, Use::Value(_)) if itself != Some(*v) => drop(self.is_seen_whole.insert(*v)),
                        _ => {}
                    }
                }
            };
            match s {
                St::Set(v, x) => {
                    let is_cell_of_itself = matches!(&x.is, Is::Parts(p) if p.len() == 1 && p[0].1.is_var() == Some(*v));
                    see(x, if is_cell_of_itself { Some(*v) } else { None });
                    let names: Vec<Sym> = if let Is::Parts(p) = &x.is { p.iter().map(|p| p.0).collect() } else { vec![] };
                    let is_first = !self.names.contains_key(v);
                    let fits = !names.is_empty() && (is_first && (is_cell_of_itself || !vars[*v as usize].is_param) || !is_first && self.names[v] == names);
                    if !fits || x.needs_a_part_that_is_set_before(*v) {
                        self.is_seen_whole.insert(*v);
                    }
                    self.names.insert(*v, names);
                }
                St::Put(p, x) => { see(p, None); see(x, None); }
                St::Do(x) | St::Return(Some(x)) => see(x, None),
                St::Call(v, _, args) => {
                    args.iter().for_each(|x| see(x, None));
                    self.is_seen_whole.extend(v.iter());
                }
                St::If(x, a, b) => { see(x, None); self.look_at(a, vars); self.look_at(b, vars); }
                St::Choose(_, x, l, d) => { see(x, None); l.iter().for_each(|l| self.look_at(&l.1, vars)); self.look_at(d, vars); }
                St::Loop(_, l) | St::Block(_, l) => self.look_at(l, vars),
                St::Return(None) | St::Break(_) | St::Continue(_) | St::Never => {}
            }
        }
    }
    fn part(&self, v: Var, n: &str) -> Option<Ex> {
        let n = sym(n);
        self.into.get(&v)?.iter().find(|p| p.0 == n).map(|p| p.1.clone())
    }
    fn uses_fit(&mut self, x: &Ex) {
        x.functions().for_each(|i| see_each_ex(&i.steps, &mut |x| self.uses_fit(x)));
        for b in &x.bits {
            let Bit::Var(v, u) = b else { continue };
            let Some(names) = self.names.get(v) else { continue };
            let has = |n: &str| names.contains(&sym(n));
            if !match u { Use::Value(_) => true, Use::Part(n) => names.contains(n), _ => has("o") && has("k") } {
                self.is_seen_whole.insert(*v);
            }
        }
    }
    fn ex(&self, x: &Ex) -> Ex {
        mapped(x, &|v, u| {
            let _ = self.into.get(&v)?;
            Some(match u {
                Use::Part(n) => self.part(v, n.str()).unwrap(),
                Use::Value(_) => return None,
                u => Ex::in_object(self.part(v, "o").unwrap(), self.part(v, "k").unwrap(), u == Use::BehindToChange),
            })
        }, &|l| self.all(l))
    }
    fn all(&self, l: Vec<St>) -> Vec<St> {
        let mut out = vec![];
        for s in l {
            match s {
                St::Set(v, x) if self.into.contains_key(&v) => {
                    let Is::Parts(parts) = x.is else { unreachable!() };
                    for (p, to) in parts.iter().zip(&self.into[&v]) {
                        let nothing_yet = p.1.is_text() == Some("undefined");
                        if let (Some(w), false) = (to.1.is_var(), nothing_yet) {
                            out.push(St::Set(w, self.ex(&p.1)));
                        }
                    }
                }
                St::Put(p, x) => {
                    let part = if let [Bit::Var(v, Use::Part(n))] = p.bits[..] { self.part(v, n.str()).and_then(|x| x.is_var()) } else { None };
                    let x = self.ex(&x);
                    out.push(match part { Some(w) => St::Set(w, x), None => St::Put(self.ex(&p), x) });
                }
                St::If(x, a, b) => out.push(St::If(self.ex(&x), self.all(a), self.all(b))),
                St::Choose(n, x, l, d) => out.push(St::Choose(n, self.ex(&x), l.into_iter().map(|(n, l)| (n, self.all(l))).collect(), self.all(d))),
                St::Loop(n, l) => out.push(St::Loop(n, self.all(l))),
                St::Block(n, l) => out.push(St::Block(n, self.all(l))),
                s => out.extend(each_ex(vec![s], &|x| self.ex(&x))),
            }
        }
        out
    }
}
fn each_set(l: &[St], f: &mut dyn FnMut(Var, &Ex)) {
    for s in l {
        each_ex_of(s, &mut |x| x.functions().for_each(|i| each_set(&i.steps, f)));
        match s {
            St::Set(v, x) => f(*v, x),
            St::If(_, a, b) => { each_set(a, f); each_set(b, f); }
            St::Loop(_, l) | St::Block(_, l) => each_set(l, f),
            St::Choose(_, _, l, d) => { l.iter().for_each(|l| each_set(&l.1, f)); each_set(d, f); }
            _ => {}
        }
    }
}
fn each_ex_of(s: &St, f: &mut dyn FnMut(&Ex)) {
    match s {
        St::Set(_, x) | St::Do(x) | St::Return(Some(x)) | St::If(x, ..) | St::Choose(_, x, ..) => f(x),
        St::Put(p, x) => { f(p); f(x); }
        St::Call(_, _, args) => args.iter().for_each(&mut *f),
        St::Loop(..) | St::Block(..) | St::Return(None) | St::Break(_) | St::Continue(_) | St::Never => {}
    }
}
fn see_each_ex(l: &[St], f: &mut dyn FnMut(&Ex)) {
    for s in l {
        each_ex_of(s, f);
        match s {
            St::If(_, a, b) => { see_each_ex(a, f); see_each_ex(b, f); }
            St::Loop(_, l) | St::Block(_, l) => see_each_ex(l, f),
            St::Choose(_, _, l, d) => { l.iter().for_each(|l| see_each_ex(&l.1, f)); see_each_ex(d, f); }
            _ => {}
        }
    }
}
fn also_inside(l: Vec<St>, f: &dyn std::ops::Fn(Vec<St>) -> Vec<St>) -> Vec<St> {
    f(each_ex(l, &|x| x.with_functions(&|l| also_inside(l, f))))
}

// WHY: what is only there to decide whether something would be dropped, or for a value nobody asks for, goes.
struct Needed(Vec<bool>);
impl Needed {
    fn does_matter(&self, s: &St) -> bool {
        match s {
            St::Set(v, x) => self.0[*v as usize] || x.does >= Does::MayStop,
            St::Do(x) => x.does >= Does::MayStop,
            St::If(x, a, b) => x.does >= Does::MayStop || a.iter().chain(b).any(|s| self.does_matter(s)),
            St::Choose(_, x, l, d) => x.does >= Does::MayStop || l.iter().flat_map(|l| &l.1).chain(d).any(|s| self.does_matter(s)),
            St::Block(_, l) => l.iter().any(|s| self.does_matter(s)),
            _ => true,
        }
    }
    fn mark(&mut self, l: &[St], more: &mut bool) {
        for s in l.iter().rev() {
            if !self.does_matter(s) {
                continue;
            }
            each_ex_of(s, &mut |x| for b in &x.bits {
                match b {
                    Bit::Var(v, _) => *more |= !std::mem::replace(&mut self.0[*v as usize], true),
                    Bit::Function(i) => self.mark(&i.steps, more),
                    Bit::Text(_) => {}
                }
            });
            match s {
                St::If(_, a, b) => { self.mark(a, more); self.mark(b, more); }
                St::Choose(_, _, l, d) => { l.iter().for_each(|l| self.mark(&l.1, more)); self.mark(d, more); }
                St::Loop(_, l) | St::Block(_, l) => self.mark(l, more),
                _ => {}
            }
        }
    }
    fn only(&self, l: Vec<St>) -> Vec<St> {
        l.into_iter().filter(|s| self.does_matter(s)).map(|s| match s {
            St::Set(v, x) if !self.0[v as usize] => St::Do(x),
            St::If(x, a, b) => St::If(x, self.only(a), self.only(b)),
            St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, self.only(l))).collect(), self.only(d)),
            St::Loop(n, l) => St::Loop(n, self.only(l)),
            St::Block(n, l) => St::Block(n, self.only(l)),
            s => s,
        }).collect()
    }
}
fn only_needed(l: Vec<St>, vars: usize) -> Vec<St> {
    let mut n = Needed(vec![false; vars]);
    let mut more = true;
    while std::mem::replace(&mut more, false) {
        n.mark(&l, &mut more);
    }
    also_inside(l, &|l| n.only(l))
}

// WHY: a variable that is given something else in the same steps is another variable from there on, and then each of them is only set once.
fn others_in_time(l: Vec<St>, is_shared: &[bool], vars: &mut Vec<Called>) -> Vec<St> {
    let mut l: Vec<St> = l.into_iter().map(|s| match s {
        St::If(x, a, b) => St::If(x, others_in_time(a, is_shared, vars), others_in_time(b, is_shared, vars)),
        St::Loop(n, l) => St::Loop(n, others_in_time(l, is_shared, vars)),
        St::Block(n, l) => St::Block(n, others_in_time(l, is_shared, vars)),
        St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, others_in_time(l, is_shared, vars))).collect(), others_in_time(d, is_shared, vars)),
        s => s,
    }).collect();
    for i in 0..l.len() {
        let St::Set(v, _) = l[i] else { continue };
        if is_shared.get(v as usize) != Some(&false) {
            continue;
        }
        let goes_straight = l[i + 1..].iter().take_while(|s| matches!(s, St::Set(..) | St::Do(_) | St::Put(..))).count();
        let Some(j) = l[i + 1..=i + goes_straight].iter().position(|s| matches!(s, St::Set(w, _) if *w == v)).map(|j| i + 1 + j) else { continue };
        let new = vars.len() as Var;
        vars.push(Called { owner: vars[v as usize].owner, ..Called::new(vars[v as usize].name.clone()) });
        let with = [(v, Ex::var(new))];
        if let St::Set(w, _) = &mut l[i] {
            *w = new;
        }
        for s in &mut l[i + 1..=j] {
            let now = each_ex(vec![std::mem::replace(s, St::Never)], &|x| replaced(&x, &with)).pop().unwrap();
            *s = now;
        }
    }
    l
}
fn mark_shared(l: &[St], inside: Owner, vars: &[Called], out: &mut [bool]) {
    for s in l {
        if let St::Set(v, _) = s {
            out[*v as usize] |= vars[*v as usize].owner != inside;
        }
        each_ex_of(s, &mut |x| for b in &x.bits {
            match b {
                Bit::Var(v, _) => out[*v as usize] |= vars[*v as usize].owner != inside,
                Bit::Function(i) => mark_shared(&i.steps, i.owner, vars, out),
                Bit::Text(_) => {}
            }
        });
        match s {
            St::If(_, a, b) => { mark_shared(a, inside, vars, out); mark_shared(b, inside, vars, out); }
            St::Loop(_, l) | St::Block(_, l) => mark_shared(l, inside, vars, out),
            St::Choose(_, _, l, d) => { l.iter().for_each(|l| mark_shared(&l.1, inside, vars, out)); mark_shared(d, inside, vars, out); }
            _ => {}
        }
    }
}

pub struct Function {
    pub params: usize,
    pub vars: Vec<Called>,
    pub steps: Vec<St>,
    pub does: Does,
    pub labels: Label,
    pub is_used_once: bool,
}
pub const FUNCTION: &str = "function ";
pub const ASYNC_FUNCTION: &str = "async function ";
impl Function {
    pub fn calls(&self, f: &mut dyn FnMut(&str)) {
        self.each_call(&mut |n| f(n.rsplit(' ').next().unwrap()));
    }
    pub fn texts(&self, f: &mut dyn FnMut(&str)) {
        see_each_ex(&self.steps, &mut |x| for b in &x.bits { if let Bit::Text(t) = b { f(t) } });
    }
    fn each_call(&self, f: &mut dyn FnMut(&str)) {
        fn all(l: &[St], f: &mut dyn FnMut(&str)) {
            for s in l {
                match s {
                    St::Call(_, n, _) => f(n),
                    St::If(_, a, b) => { all(a, f); all(b, f); }
                    St::Loop(_, l) | St::Block(_, l) => all(l, f),
                    St::Choose(_, _, l, d) => { l.iter().for_each(|l| all(&l.1, f)); all(d, f); }
                    _ => {}
                }
            }
        }
        all(&self.steps, f)
    }
    // WHY: what is this small is shorter than a call of it, once its parts have gone to where they're used.
    fn is_small(&self) -> bool {
        const MOST: usize = 5;
        const MOST_OF_WHAT_IS_USED_ONCE: usize = 150;
        let is_short = if self.is_used_once { self.steps.iter().map(size_without_functions).sum::<usize>() <= MOST_OF_WHAT_IS_USED_ONCE } else { self.steps.iter().map(size).sum::<usize>() <= MOST };
        is_short && !matches!(self.steps.last(), Some(St::Never))
    }
    pub fn settle(&mut self, others: &Map<String, Function>) {
        let l = std::mem::take(&mut self.steps);
        let l = self.with_small_ones(l, others);
        let short = |l: Vec<St>| also_inside(l, &|l| {
            let mut l = shorter(l, &[]);
            if let Some(St::Return(None)) = l.last() {
                l.pop();
            }
            l
        });
        let mut l = short(l);
        let mut stays: Vec<bool> = self.vars.iter().map(|v| v.is_param).collect();
        for _ in 0..40 {
            let before = l.iter().map(size).sum::<usize>();
            let mut is_shared = vec![false; self.vars.len()];
            mark_shared(&l, THE_FUNCTION_ITSELF, &self.vars, &mut is_shared);
            let mut uses = vec![0; self.vars.len()];
            see_each_ex(&l, &mut |x| x.each_var(&mut |v| uses[v as usize] += 1));
            let ways = Known { uses: &uses, is_shared: &is_shared };
            l = only_needed(also_inside(l, &|l| joined(ways.all(each_ex(l, &known)))), self.vars.len());
            let mut is_shared = vec![false; self.vars.len()];
            mark_shared(&l, THE_FUNCTION_ITSELF, &self.vars, &mut is_shared);
            let vars = std::cell::RefCell::new(std::mem::take(&mut self.vars));
            l = also_inside(l, &|l| others_in_time(l, &is_shared, &mut vars.borrow_mut()));
            self.vars = vars.into_inner();
            stays.resize(self.vars.len(), false);
            stays.iter_mut().zip(&self.vars).for_each(|(s, v)| *s = v.is_param);
            let (new, is_apart) = self.taken_apart(l);
            l = new;
            stays.resize(self.vars.len(), false);
            let mut count = Count::new(&self.vars);
            count.all(&l);
            let mut same = vec![];
            literal_or_other_name(&l, &count, &self.vars, &mut same);
            if !same.is_empty() {
                l = each_ex(l, &|x| {
                    let mut uses = false;
                    x.each_var(&mut |v| uses |= same.iter().any(|s| s.0 == v));
                    if !uses {
                        return x;
                    }
                    let mine: Vec<(Var, Ex)> = same.iter().filter(|s| { let mut n = false; x.each_var(&mut |v| n |= v == s.0); n }).cloned().collect();
                    replaced(&x, &mine)
                });
                count = Count::new(&self.vars);
                count.all(&l);
            }
            l = short(also_inside(put_together(seen_without_a_pointer(l, &self.vars), &count, &stays), &|l| each_ex(l, &known)));
            if before == l.iter().map(size).sum::<usize>() && same.is_empty() && !is_apart {
                break;
            }
        }
        self.does = does(&l);
        self.steps = l;
    }
    fn taken_apart(&mut self, l: Vec<St>) -> (Vec<St>, bool) {
        let mut a = Apart::default();
        a.look_at(&l, &self.vars);
        see_each_ex(&l, &mut |x| a.uses_fit(x));
        let gone: Vec<Var> = a.names.keys().copied().filter(|v| !a.is_seen_whole.contains(v)).collect();
        if gone.is_empty() {
            return (l, false);
        }
        let mut same_key: Map<Var, Option<Ex>> = Map::default();
        each_set(&l, &mut |v, x| {
            let Some(k) = x.part(sym("k")).filter(|k| k.is_text().is_some()) else { return drop(same_key.insert(v, None)) };
            let e = same_key.entry(v).or_insert_with(|| Some(k.clone()));
            if e.as_ref().is_some_and(|e| e.is_text() != k.is_text()) {
                *e = None;
            }
        });
        let mut gone = gone;
        gone.sort_unstable();
        for v in gone {
            let names = &a.names[&v];
            let is_pointer = names[0].str() == "o" && names.get(1).is_some_and(|n| n.str() == "k");
            let into = names.iter().map(|n| {
                if let (true, "k", Some(Some(k))) = (is_pointer, n.str(), same_key.get(&v)) {
                    return (*n, k.clone());
                }
                if names.len() == 1 || is_pointer && n.str() == "o" {
                    return (*n, Ex::var(v));
                }
                let name = if self.vars[v as usize].name == "t" && !is_pointer { n.str().trim_start_matches('_').to_string() } else { format!("{}_{}", self.vars[v as usize].name, n.str().trim_start_matches('_')) };
                let name = if name.starts_with(|c: char| c.is_ascii_digit()) { format!("t{name}") } else { name };
                self.vars.push(Called { owner: self.vars[v as usize].owner, ..Called::new(name) });
                (*n, Ex::var(self.vars.len() as Var - 1))
            }).collect();
            a.into.insert(v, into);
        }
        (a.all(l), true)
    }
    fn with_small_ones(&mut self, l: Vec<St>, others: &Map<String, Function>) -> Vec<St> {
        let mut out = vec![];
        for s in l {
            match s {
                St::Call(v, n, mut args) if n.starts_with(FUNCTION) || n.starts_with(ASYNC_FUNCTION) => {
                    let is_async = n.starts_with(ASYNC_FUNCTION);
                    let name = n.rsplit(' ').next().unwrap();
                    let own = args.len();
                    // WHY: who calls it gives everything its place, also what is empty.
                    let places = n.split(' ').rev().nth(1).unwrap()[1..].trim_end_matches('-').to_string();
                    let first = self.vars.len() as Var;
                    let own_places = |vars: &mut Vec<Called>, mut given: std::ops::Range<Var>| -> Vec<Var> {
                        places.chars().map(|c| if c == 'x' { given.next().unwrap() } else {
                            vars.push(Called { is_param: true, owner: first, ..Called::new("_") });
                            vars.len() as Var - 1
                        }).collect()
                    };
                    // WHY: a function is known by the number of its first variable, so one without any still needs that number for itself.
                    let owner = first;
                    self.vars.push(Called { is_param: true, owner, ..Called::new("_") });
                    let first = first + 1;
                    let written_here = others.get(name).filter(|f| is_async || f.is_used_once || f.is_small());
                    let Some(f) = written_here else {
                        let given = first..first + places.matches('x').count() as Var;
                        self.vars.extend(given.clone().map(|_| Called { is_param: true, owner, ..Called::new("a") }));
                        args.extend(given.clone().map(Ex::var));
                        let params = own_places(&mut self.vars, given);
                        let steps = vec![St::Return(Some(Ex::call(name, args, Does::Changes)))];
                        out.push(St::Set(v.unwrap(), Ex::bit(Bit::Function(Box::new(Inner { owner, params, steps, is_async })), Does::Nothing).mine()));
                        continue;
                    };
                    let itself = |o: Owner| if o == THE_FUNCTION_ITSELF { owner } else { o + first };
                    self.vars.extend(f.vars.iter().enumerate().map(|(i, v)| if i < own { Called::new(v.name.clone()) } else { Called { owner: itself(v.owner), is_param: v.is_param, name: v.name.clone() } }));
                    out.extend(args.into_iter().enumerate().map(|(i, a)| St::Set(first + i as Var, a)));
                    let to: Vec<Var> = (0..f.vars.len() as Var).map(|v| v + first).collect();
                    let params = own_places(&mut self.vars, own as Var + first..f.params as Var + first);
                    let inner = Inner { owner, params, steps: renumbered(f.steps.clone(), &to), is_async };
                    out.push(St::Set(v.unwrap(), Ex::bit(Bit::Function(Box::new(inner)), Does::Nothing).mine()));
                }
                St::Call(v, n, args) => {
                    let Some(f) = others.get(&n) else {
                        let x = Ex::call(&n, args, Does::Changes).mine();
                        out.push(match v { Some(v) => St::Set(v, x), None => St::Do(x) });
                        continue;
                    };
                    if !f.is_small() {
                        let x = Ex::call(&n, args, f.does).mine();
                        out.push(match v { Some(v) => St::Set(v, x), None => St::Do(x) });
                        continue;
                    }
                    let first = self.vars.len() as Var;
                    self.vars.extend(f.vars.iter().map(|v| match v.owner {
                        THE_FUNCTION_ITSELF => Called::new(v.name.clone()),
                        o => Called { owner: o + first, is_param: v.is_param, name: v.name.clone() },
                    }));
                    out.extend(args.into_iter().enumerate().map(|(i, a)| St::Set(first + i as Var, a)));
                    let label = self.labels;
                    self.labels += 1;
                    let to: Vec<Var> = (0..f.vars.len() as Var).map(|v| v + first).collect();
                    let l = each_ex(f.steps.clone(), &|mut x| { x.renumber(&to); x });
                    let l = Moved { first, result: v, label, labels: vec![], next: &mut self.labels }.all(l);
                    out.push(St::Block(label, l));
                }
                St::If(x, a, b) => out.push(St::If(x, self.with_small_ones(a, others), self.with_small_ones(b, others))),
                St::Loop(n, l) => out.push(St::Loop(n, self.with_small_ones(l, others))),
                St::Block(n, l) => out.push(St::Block(n, self.with_small_ones(l, others))),
                St::Choose(n, x, l, d) => out.push(St::Choose(n, x, l.into_iter().map(|(n, l)| (n, self.with_small_ones(l, others))).collect(), self.with_small_ones(d, others))),
                s => out.push(s),
            }
        }
        out
    }
    pub fn show(&self, name: &str, taken: &dyn std::ops::Fn(&str) -> bool, knows_what_is_held: bool) -> String {
        let mut count = Count::new(&self.vars);
        count.all(&self.steps);
        let mut used: Set<String> = Set::default();
        let mut names = vec![];
        let mut had: Map<&str, u32> = Map::default();
        for (i, v) in self.vars.iter().enumerate() {
            if count.uses[i] + count.sets[i] == 0 && !v.is_param {
                names.push(String::new());
                continue;
            }
            let mut n = v.name.clone();
            let k = had.entry(&v.name).or_insert(1);
            if *k > 1 {
                n = format!("{}{k}", v.name);
            }
            while is_word(&n) || taken(&n) || !used.insert(n.clone()) {
                *k += 1;
                n = format!("{}{k}", v.name);
            }
            names.push(n);
        }
        let mut p = Print { out: String::new(), names, count, declared: self.vars.iter().map(|v| v.is_param).collect(), around: vec![], deep: 1, inside: THE_FUNCTION_ITSELF, knows_what_is_held };
        let mut first = vec![];
        p.list(&self.steps, &mut first);
        let first = p.told_first(first).map_or(String::new(), |f| format!("  {f}"));
        format!("function {name}({}) {{\n{first}{}}}\n", p.names[..self.params].join(", "), p.out)
    }
}
pub fn renumbered(l: Vec<St>, to: &[Var]) -> Vec<St> {
    each_ex(l, &|mut x| { x.renumber(to); x }).into_iter().map(|s| set_renumbered(s, to)).collect()
}
fn set_renumbered(s: St, to: &[Var]) -> St {
    let all = |l: Vec<St>| l.into_iter().map(|s| set_renumbered(s, to)).collect();
    match s {
        St::Set(v, x) => St::Set(to[v as usize], x),
        St::Call(v, n, args) => St::Call(v.map(|v| to[v as usize]), n, args),
        St::If(x, a, b) => St::If(x, all(a), all(b)),
        St::Choose(n, x, l, d) => St::Choose(n, x, l.into_iter().map(|(n, l)| (n, all(l))).collect(), all(d)),
        St::Loop(n, l) => St::Loop(n, all(l)),
        St::Block(n, l) => St::Block(n, all(l)),
        s => s,
    }
}
impl Inner {
    fn renumbered(&self, to: &[Var]) -> Inner {
        Inner { owner: to[self.owner as usize], params: self.params.iter().map(|v| to[*v as usize]).collect(), steps: renumbered(self.steps.clone(), to), is_async: self.is_async }
    }
}
impl Ex {
    fn renumber(&mut self, to: &[Var]) {
        for b in &mut self.bits {
            match b {
                Bit::Var(v, _) => *v = to[*v as usize],
                Bit::Function(i) => **i = i.renumbered(to),
                Bit::Text(_) => {}
            }
        }
        if let Is::Parts(all) = &mut self.is {
            all.iter_mut().for_each(|p| p.1.renumber(to));
        }
    }
}
struct Moved<'a> {
    first: Var,
    result: Option<Var>,
    label: Label,
    labels: Vec<(Label, Label)>,
    next: &'a mut Label,
}
impl Moved<'_> {
    fn new(&mut self, n: Label) -> Label {
        *self.next += 1;
        self.labels.push((n, *self.next - 1));
        *self.next - 1
    }
    fn there(&self, n: Label) -> Label {
        self.labels.iter().rev().find(|l| l.0 == n).unwrap().1
    }
    fn all(&mut self, l: Vec<St>) -> Vec<St> {
        let mut out = vec![];
        for s in l {
            let s = match s {
                St::Set(v, x) => St::Set(v + self.first, x),
                St::Return(x) => {
                    if let Some(x) = x {
                        out.push(match self.result { Some(v) => St::Set(v, x), None => St::Do(x) });
                    }
                    St::Break(self.label)
                }
                St::If(x, a, b) => St::If(x, self.all(a), self.all(b)),
                St::Loop(n, l) => St::Loop(self.new(n), self.all(l)),
                St::Block(n, l) => St::Block(self.new(n), self.all(l)),
                St::Choose(n, x, l, d) => St::Choose(self.new(n), x, l.into_iter().map(|(n, l)| (n, self.all(l))).collect(), self.all(d)),
                St::Break(n) => St::Break(self.there(n)),
                St::Continue(n) => St::Continue(self.there(n)),
                s => s,
            };
            out.push(s);
        }
        out
    }
}
fn does(l: &[St]) -> Does {
    let mut most = Does::Nothing;
    let mut see = |d: Does| if d > most { most = d };
    for s in l {
        match s {
            St::Set(_, x) | St::Do(x) | St::Return(Some(x)) => see(x.does),
            St::Call(..) | St::Put(..) => see(Does::Changes),
            St::If(x, a, b) => { see(x.does); see(does(a)); see(does(b)); }
            St::Loop(_, l) => { see(Does::MayStop); see(does(l)); }
            St::Block(_, l) => see(does(l)),
            St::Choose(_, x, l, d) => { see(x.does); see(does(d)); l.iter().for_each(|l| see(does(&l.1))); }
            St::Never => see(Does::MayStop),
            St::Return(None) | St::Break(_) | St::Continue(_) => {}
        }
    }
    most
}
fn size(s: &St) -> usize {
    let mut n = 0;
    see_each_ex(std::slice::from_ref(s), &mut |x| x.functions().for_each(|i| n += i.steps.iter().map(size).sum::<usize>()));
    n + size_without_functions(s)
}
fn size_without_functions(s: &St) -> usize {
    1 + match s {
        St::If(_, a, b) => a.iter().chain(b).map(size_without_functions).sum::<usize>(),
        St::Loop(_, l) | St::Block(_, l) => l.iter().map(size_without_functions).sum(),
        St::Choose(_, _, l, d) => l.iter().flat_map(|x| &x.1).chain(d).map(size_without_functions).sum(),
        _ => 0,
    }
}
pub fn is_word(n: &str) -> bool {
    const WORDS: &str = " arguments await break case catch class const continue debugger default delete do else enum eval export extends false finally for function if implements import in instanceof interface let new null package private protected public return static super switch this throw true try typeof var void while with yield undefined P window Text ";
    WORDS.contains(&format!(" {n} ")) || OF_THE_BROWSER.split(' ').any(|w| w == n)
}
struct Around {
    label: Label,
    is_loop: bool,
    is_choice: bool,
}
struct Print {
    out: String,
    names: Vec<String>,
    count: Count,
    declared: Vec<bool>,
    around: Vec<Around>,
    deep: usize,
    inside: Owner,
    knows_what_is_held: bool,
}
impl Print {
    fn ex(&mut self, x: &Ex) -> String {
        let mut out = String::new();
        for b in &x.bits {
            match b {
                Bit::Text(t) => out.push_str(t),
                Bit::Var(v, u) => {
                    let n = &self.names[*v as usize];
                    out.push_str(&match u {
                        Use::Value(_) => n.clone(),
                        Use::Part(p) => named(*p).replace("{}", n),
                        _ => format!("{n}.o[{n}.k]"),
                    });
                }
                Bit::Function(i) => out.push_str(&self.function(i)),
            }
        }
        out
    }
    // WHY: `$mine` is what `await` tells of when others run, see `begins` in run.js.
    fn function(&mut self, i: &Inner) -> String {
        let written = self.function_as_it_is(i);
        if !i.is_async || !self.knows_what_is_held {
            return written;
        }
        let (params, body) = written.split_once(") => ").unwrap();
        let body = body.strip_prefix('{').and_then(|b| b.strip_suffix('}')).map_or_else(|| format!("return {body};"), String::from);
        format!("{params}) => {{ const $mine = begins(); try {{ {body} }} catch ($why) {{ let_go($mine.me_); throw $why; }} finally {{ ends($mine); }} }}")
    }
    fn function_as_it_is(&mut self, i: &Inner) -> String {
        let how = if i.is_async { "async " } else { "" };
        let params = i.params.iter().map(|v| self.names[*v as usize].clone()).collect::<Vec<_>>().join(", ");
        if let [St::Return(Some(x)) | St::Do(x)] = &i.steps[..] {
            let x = self.ex(x);
            return if x.starts_with('{') { format!("{how}({params}) => ({x})") } else { format!("{how}({params}) => {x}") };
        }
        let around = (std::mem::take(&mut self.out), std::mem::take(&mut self.around), std::mem::replace(&mut self.inside, i.owner));
        let mut first = vec![];
        self.inside(&i.steps, &mut first);
        let first = self.told_first(first);
        let inner = std::mem::take(&mut self.out);
        (self.out, self.around, self.inside) = around;
        if inner.is_empty() { return format!("{how}({params}) => {{}}") }
        format!("{how}({params}) => {{\n{}{inner}{}}}", first.map_or(String::new(), |f| format!("{}{f}", "  ".repeat(self.deep + 1))), "  ".repeat(self.deep))
    }
    fn told_first(&self, mut vars: Vec<Var>) -> Option<String> {
        vars.sort_unstable();
        let all: Vec<&str> = vars.iter().map(|v| self.names[*v as usize].as_str()).collect();
        if all.is_empty() { None } else { Some(format!("let {};\n", all.join(", "))) }
    }
    fn label(&self, n: Label) -> String {
        const NAMES: [&str; 6] = ["out_", "done_", "end_", "again_", "next_", "rest_"];
        let i = self.around.iter().position(|a| a.label == n).expect("it's inside of what it leaves");
        NAMES.get(i).map_or_else(|| format!("out{i}_"), |n| n.to_string())
    }
    fn line(&mut self, s: &str) {
        self.out.push_str(&"  ".repeat(self.deep));
        self.out.push_str(s);
        self.out.push('\n');
    }
    fn inside(&mut self, l: &[St], first: &mut Vec<Var>) {
        self.deep += 1;
        self.list(l, first);
        self.deep -= 1;
    }
    fn list(&mut self, l: &[St], first: &mut Vec<Var>) {
        for (i, s) in l.iter().enumerate() {
            match s {
                St::Set(v, x) => {
                    let at = *v as usize;
                    let mut how = "";
                    if !self.declared[at] {
                        let mut here = Count::inside(self.count.owners.clone(), self.inside);
                        here.all(&l[i..]);
                        let itself = { let mut n = 0; x.each_var(&mut |w| n += (w == *v) as u32); n > 0 };
                        if !itself && here.uses[at] == self.count.uses[at] && here.sets[at] == self.count.sets[at] {
                            how = if self.count.sets[at] == 1 { "const " } else { "let " };
                        } else {
                            first.push(*v);
                        }
                        self.declared[at] = true;
                    }
                    let x = self.ex(x);
                    let line = format!("{how}{} = {x};", self.names[at]);
                    self.line(&line);
                }
                St::Put(p, x) => {
                    let (p, x) = (self.ex(p), self.ex(x));
                    let line = match p.strip_prefix("at(").and_then(|p| p.strip_suffix(')')) { Some(p) => format!("put({p}, {x});"), None => format!("{p} = {x};") };
                    self.line(&line);
                }
                St::Do(x) => {
                    let line = self.ex(x) + ";";
                    // WHY: at the start of a line this would be a block.
                    let line = if line.starts_with('{') { format!("({});", line.trim_end_matches(';')) } else { line };
                    self.line(&line);
                }
                St::Return(None) => self.line("return;"),
                St::Return(Some(x)) => {
                    let line = format!("return {};", self.ex(x));
                    self.line(&line);
                }
                St::If(x, a, b) => {
                    let x = self.ex(x);
                    if let ([one], []) = (&a[..], &b[..]) {
                        if matches!(one, St::Return(_) | St::Break(_) | St::Continue(_) | St::Do(_)) {
                            let at = self.out.len();
                            self.list(a, first);
                            let line = self.out.split_off(at);
                            self.line(&format!("if ({x}) {}", line.trim()));
                            continue;
                        }
                    }
                    self.line(&format!("if ({x}) {{"));
                    self.inside(a, first);
                    self.otherwise(b, first);
                }
                St::Loop(n, l) => {
                    let (start, l) = match &l[..] {
                        [St::If(x, a, b), rest @ ..] if b.is_empty() && matches!(a[..], [St::Break(m)] if m == *n) => (format!("while ({}) {{", self.ex(&not(x.clone()))), rest),
                        l => ("for (;;) {".to_string(), l),
                    };
                    // WHY: a function made in there keeps the variable of its own time around.
                    let mut in_loop = vec![];
                    self.with_label(*n, &start, true, false, |me| {
                        let at = me.out.len();
                        me.inside(l, &mut in_loop);
                        let mut here = Count::inside(me.count.owners.clone(), me.inside);
                        here.all(l);
                        let (own, others): (Vec<Var>, Vec<Var>) = in_loop.iter().partition(|v| here.uses[**v as usize] == me.count.uses[**v as usize] && here.sets[**v as usize] == me.count.sets[**v as usize]);
                        if let Some(line) = me.told_first(own) {
                            me.out.insert_str(at, &format!("{}{line}", "  ".repeat(me.deep + 1)));
                        }
                        first.extend(others);
                    });
                    self.line("}");
                }
                St::Block(n, l) => {
                    self.with_label(*n, "{", false, false, |me| me.inside(l, first));
                    self.line("}");
                }
                St::Choose(n, x, l, d) => {
                    if l.is_empty() {
                        self.list(d, first);
                        continue;
                    }
                    if let ([(k, a)], true) = (&l[..], x.is_var().is_some() || l.len() == 1) {
                        if k.len() == 1 && !jumps_to(a, *n) && !jumps_to(d, *n) {
                            let x = Ex::two("===", EQUAL, x.clone(), Ex::text(k[0].clone(), WHOLE));
                            self.list(&[St::If(x, a.clone(), d.clone())], first);
                            continue;
                        }
                    }
                    let start = format!("switch ({}) {{", self.ex(x));
                    self.with_label(*n, &start, false, true, |me| {
                        for (k, l) in l {
                            let k: Vec<String> = k.iter().map(|k| format!("case {k}:")).collect();
                            me.case(&k.join(" "), l, first);
                        }
                        if !d.is_empty() {
                            me.case("default:", d, first);
                        }
                    });
                    self.line("}");
                }
                St::Break(n) => {
                    let near = self.around.iter().rev().find(|a| a.is_loop || a.is_choice).is_some_and(|a| a.label == *n);
                    let line = if near { "break;".to_string() } else { format!("break {};", self.label(*n)) };
                    self.line(&line);
                }
                St::Continue(n) => {
                    let near = self.around.iter().rev().find(|a| a.is_loop).is_some_and(|a| a.label == *n);
                    let line = if near { "continue;".to_string() } else { format!("continue {};", self.label(*n)) };
                    self.line(&line);
                }
                St::Call(..) => unreachable!("calls are values by now"),
                St::Never => {}
            }
        }
    }
    fn case(&mut self, k: &str, l: &[St], first: &mut Vec<Var>) {
        self.deep += 1;
        self.line(&format!("{k} {{"));
        self.inside(l, first);
        if goes_on(l) || matches!(l.last(), Some(St::Never)) {
            self.deep += 1;
            self.line("break;");
            self.deep -= 1;
        }
        self.line("}");
        self.deep -= 1;
    }
    fn otherwise(&mut self, b: &[St], first: &mut Vec<Var>) {
        match b {
            [] => self.line("}"),
            [St::If(x, a, b)] => {
                let line = format!("}} else if ({}) {{", self.ex(x));
                self.line(&line);
                self.inside(a, first);
                self.otherwise(b, first);
            }
            _ => {
                self.line("} else {");
                self.inside(b, first);
                self.line("}");
            }
        }
    }
    fn with_label(&mut self, n: Label, start: &str, is_loop: bool, is_choice: bool, f: impl FnOnce(&mut Print)) {
        let at = self.out.len();
        self.around.push(Around { label: n, is_loop, is_choice });
        f(self);
        let label = self.label(n);
        self.around.pop();
        let inner = self.out.split_off(at);
        if inner.contains(&format!("break {label};")) || inner.contains(&format!("continue {label};")) { self.line(&format!("{label}: {start}")) } else { self.line(start) }
        self.out.push_str(&inner);
    }
}
