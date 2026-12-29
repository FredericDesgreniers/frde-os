//! An app between two inputs is plain data: its top-level variables as JSON.
//! Loading and saving them must lose nothing the code could notice, since that
//! happens around every single input.
//!
//! JSON has no word for some things, so these are objects with one `$` key:
//! `$same` (another path to the same thing), `$undefined`, `$number`, `$date`,
//! `$set`, `$map`, and `$object` for objects that would look like one of these.
use crate::run::{Cell, Machine, Res, Value};
use alloc::{
    format,
    rc::Rc,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_json::{json, FromJson, Map, ToJson, Value as Json};

const MAX_DEPTH: u32 = 60;

/// An object as JSON. Even one with a single value takes hundreds of bytes, far more
/// than its text, so there is no other way to make one from what an app has.
#[derive(Default)]
pub struct Fields(Map);
impl Fields {
    /// The first comes with a table and room for a few more. When that's full, all of
    /// it moves to twice the room.
    const FIRST: usize = 640;
    const MORE: usize = 130;
    pub fn put(&mut self, m: &mut Machine, name: &str, v: Json) -> Res<()> {
        m.hold(if self.0.is_empty() { Self::FIRST } else { Self::MORE })?;
        // Making and clearing away an object takes about this long.
        m.work(if self.0.is_empty() { 3 } else { 0 })?;
        m.charge(name.len())?;
        self.0.insert(name.into(), v);
        Ok(())
    }
    pub fn done(self) -> Map {
        self.0
    }
    /// One of the objects that say what JSON has no word for.
    fn only(m: &mut Machine, name: &str, v: Json) -> Res<Json> {
        let mut out = Fields::default();
        out.put(m, name, v)?;
        Ok(Json::Object(out.0))
    }
}

#[derive(Clone)]
enum Step {
    Key(Rc<str>),
    Index(usize),
}

/// Where in the variables something was found.
#[derive(Default)]
struct Seen {
    /// For each cell, its place in `places` plus one.
    cells: Vec<u32>,
    places: Vec<(u32, Step)>,
    /// How many `$same` were written.
    links: usize,
}

impl Seen {
    fn add(&mut self, parent: u32, step: Step) -> u32 {
        self.places.push((parent, step));
        self.places.len() as u32
    }
    /// The same thing may be found very often, so each path is paid for before it's made.
    fn path(&self, m: &mut Machine, mut at: u32) -> Res<Json> {
        let mut out = vec![];
        while at > 0 {
            let (parent, step) = &self.places[at as usize - 1];
            m.charge(64 + if let Step::Key(k) = step { k.len() } else { 0 })?;
            out.push(match step {
                Step::Key(k) => json!(&**k),
                Step::Index(i) => json!(i),
            });
            at = *parent;
        }
        out.reverse();
        Ok(Json::Array(out))
    }
}

/// Something that refers to a place that may not be loaded yet.
enum Link {
    Var(usize),
    Prop(u32, Rc<str>),
    Item(u32, usize),
    Entry(u32, usize, bool),
}
type Links<'a> = Vec<(Link, &'a Json)>;

fn special(j: &Json) -> Option<(&str, &Json)> {
    let o = j.as_object().filter(|o| o.len() == 1)?;
    let (k, v) = o.iter().next()?;
    k.starts_with('$').then_some((k.as_str(), v))
}

fn cell(v: &Value) -> Option<u32> {
    match v {
        Value::Object(i) | Value::Array(i) | Value::Function(i) | Value::Table(i) => Some(*i),
        _ => None,
    }
}

impl Machine<'_> {
    /// Every variable that can change, as JSON. Constants are left out while
    /// they are as in `constants`: the code makes them again.
    pub fn save(&mut self, initial: &[Value], constants: Option<&Map>) -> Res<Json> {
        let mut seen = Seen { cells: vec![0; self.cells.len()], ..Default::default() };
        let vars = self.globals();
        for (name, v, _) in &vars {
            if let Value::Function(i) = v {
                if seen.cells[*i as usize] == 0 {
                    seen.cells[*i as usize] = seen.add(0, Step::Key(name.clone()));
                }
            }
        }
        let mut out = Fields::default();
        for (n, (name, v, constant)) in vars.iter().enumerate() {
            let first = initial.get(n);
            let unchanged = matches!((v, first), (Value::Function(a), Some(Value::Function(b))) if a == b);
            if unchanged || (*constant && cell(v).is_none()) {
                continue;
            }
            let links = seen.links;
            let at = seen.add(0, Step::Key(name.clone()));
            let Some(j) = self.save_value(v, first, &mut seen, at, 0)? else { continue };
            // One with links must stay, or it would lead to the wrong things.
            let fixed = *constant && seen.links == links;
            let wanted = match constants {
                Some(c) => !fixed || c.get(name) != Some(&j),
                // Finding out what the constants are.
                None => fixed,
            };
            if wanted {
                out.put(self, name, j)?;
            }
        }
        if constants.is_some() {
            self.nothing_hidden(&seen)?;
        }
        Ok(Json::Object(out.done()))
    }

    fn save_value(&mut self, v: &Value, first: Option<&Value>, seen: &mut Seen, at: u32, depth: u32) -> Res<Option<Json>> {
        self.work(1)?;
        if depth > MAX_DEPTH {
            return self.throw("the app's variables are nested too deeply");
        }
        if let Some(i) = cell(v) {
            let known = seen.cells[i as usize];
            if known > 0 {
                seen.links += 1;
                let path = seen.path(self, known)?;
                return Fields::only(self, "$same", path).map(Some);
            }
            seen.cells[i as usize] = at;
        }
        Ok(Some(match v {
            Value::Undefined => Fields::only(self, "$undefined", true.into())?,
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(*b),
            Value::Num(n) if !n.is_finite() => Fields::only(self, "$number", crate::run::number(*n).into())?,
            Value::Num(n) if libm::trunc(*n) == *n && n.abs() < 9e15 => Json::from(*n as i64),
            Value::Num(n) => Json::from(*n),
            Value::Date(t) => Fields::only(self, "$date", if t.is_finite() { Json::from(*t) } else { Json::Null })?,
            Value::Str(s) => {
                self.charge(s.len())?;
                Json::String(s.to_string())
            }
            Value::Array(i) => {
                let items = self.copy_list(*i)?;
                self.hold(items.len() * crate::lib_calls::VALUE)?;
                let mut out = Vec::with_capacity(items.len());
                for (n, v) in items.iter().enumerate() {
                    let first = match first {
                        Some(Value::Array(f)) => self.list(*f).get(n).cloned(),
                        _ => None,
                    };
                    let here = seen.add(at, Step::Index(n));
                    // The code makes the same function again in the same place.
                    let j = self.save_value(v, first.as_ref(), seen, here, depth + 1)?;
                    out.push(match j {
                        Some(j) => j,
                        None => {
                            let path = seen.path(self, here)?;
                            Fields::only(self, "$same", path)?
                        }
                    });
                }
                Json::Array(out)
            }
            Value::Object(i) => {
                let props = self.copy_props(*i)?;
                let mut out = Fields::default();
                for (k, v) in &props {
                    if matches!(v, Value::Undefined) {
                        continue;
                    }
                    let first = match first {
                        Some(Value::Object(f)) => self.prop(*f, k)?,
                        _ => None,
                    };
                    let here = seen.add(at, Step::Key(k.clone()));
                    if let Some(j) = self.save_value(v, first.as_ref(), seen, here, depth + 1)? {
                        out.put(self, k, j)?;
                    }
                }
                let out = out.done();
                match out.iter().next() {
                    Some((k, _)) if out.len() == 1 && k.starts_with('$') => {
                        let (k, v) = out.into_iter().next().unwrap_or_default();
                        Fields::only(self, "$object", json!([k, v]))?
                    }
                    _ => Json::Object(out),
                }
            }
            Value::Table(i) => {
                let (set, entries) = self.copy_table(*i)?;
                let mut out = Vec::with_capacity(entries.len());
                for (n, (k, v)) in entries.iter().enumerate() {
                    let entry = seen.add(at, Step::Index(n));
                    let mut part = |m: &mut Self, v: &Value, which: usize| {
                        let here = seen.add(entry, Step::Index(which));
                        m.save_value(v, None, seen, here, depth + 2).map(Option::unwrap_or_default)
                    };
                    let k = part(self, k, 0)?;
                    out.push(if set { k } else { json!([k, part(self, v, 1)?]) });
                }
                Fields::only(self, if set { "$set" } else { "$map" }, Json::Array(out))?
            }
            Value::Function(i) if matches!(first, Some(Value::Function(f)) if f == i) => return Ok(None),
            Value::Function(_) | Value::Native(_) => {
                let path = seen.path(self, at)?;
                let path: Vec<String> = path.as_array().into_iter().flatten().map(|p| p.as_str().map_or(p.to_string(), String::from)).collect();
                return self.throw(&format!(
                    "{} is a function made while the app runs, and only data is kept between inputs. Write it as a function at the top level instead",
                    path.join(".")
                ));
            }
        }))
    }

    /// Data that only a closure can see would be forgotten, so refuse it.
    fn nothing_hidden(&mut self, seen: &Seen) -> Res<()> {
        let lost = |i: usize| self.touched[i] && seen.cells[i] == 0 && !matches!(self.cells[i], Cell::Scope { .. });
        if !(0..self.touched.len()).any(lost) {
            return Ok(());
        }
        let mut reached = vec![false; self.cells.len()];
        let mut left = vec![0u32];
        while let Some(i) = left.pop() {
            if core::mem::replace(&mut reached[i as usize], true) {
                continue;
            }
            match &self.cells[i as usize] {
                Cell::Object(p) => left.extend(p.iter().filter_map(|(_, v)| cell(v))),
                Cell::Array(a) => left.extend(a.iter().filter_map(cell)),
                Cell::Table { entries, .. } => left.extend(entries.iter().flat_map(|(k, v)| [cell(k), cell(v)]).flatten()),
                Cell::Function { scope, .. } => left.push(*scope),
                Cell::Scope { vars, parent } => {
                    left.extend(vars.iter().filter_map(|v| cell(&v.value)));
                    left.extend(parent);
                }
            }
        }
        if (0..self.touched.len()).any(|i| lost(i) && reached[i]) {
            return self.throw("this changes data that only a function can see, which isn't kept. Move it to a variable at the top level");
        }
        Ok(())
    }

    /// Put saved variables in place of the ones the code just made.
    pub fn load(&mut self, saved: &Json, initial: &[Value]) -> Res<()> {
        let Some(saved) = saved.as_object() else { return Ok(()) };
        let vars = self.globals();
        let mut links = vec![];
        for (n, (name, ..)) in vars.iter().enumerate() {
            if let Some(j) = saved.get(name) {
                let v = self.load_value(j, initial.get(n), &mut links, &|| Link::Var(n))?;
                self.set_global(n, v);
            }
        }
        self.link(links)
    }

    fn link(&mut self, links: Links) -> Res<()> {
        for (from, path) in links {
            let v = self.at(path).unwrap_or(Value::Undefined);
            match from {
                Link::Var(n) => self.set_global(n, v),
                Link::Prop(o, k) => self.set_prop(o, k, v)?,
                Link::Item(a, n) => self.list_mut(a)?[n] = v,
                Link::Entry(t, n, false) => self.table_mut(t)?[n].0 = v,
                Link::Entry(t, n, true) => self.table_mut(t)?[n].1 = v,
            }
        }
        Ok(())
    }

    /// What is at a path from the top level.
    fn at(&mut self, path: &Json) -> Option<Value> {
        let mut steps = path.as_array()?.iter();
        let first = steps.next()?.as_str()?;
        let mut v = self.global(first)?;
        while let Some(s) = steps.next() {
            v = match v {
                Value::Object(i) => self.prop(i, s.as_str()?).ok()??,
                Value::Array(i) => self.list(i).get(s.as_u64()? as usize)?.clone(),
                Value::Table(i) => {
                    let which = steps.next()?.as_u64()?;
                    let (k, v) = self.table(i).1.get(s.as_u64()? as usize)?;
                    if which == 0 { k.clone() } else { v.clone() }
                }
                _ => return None,
            };
        }
        Some(v)
    }

    fn load_value<'a>(&mut self, j: &'a Json, first: Option<&Value>, links: &mut Links<'a>, from: &dyn Fn() -> Link) -> Res<Value> {
        self.work(1)?;
        Ok(match (special(j), j) {
            (Some(("$same", path)), _) => {
                links.push((from(), path));
                Value::Undefined
            }
            (Some(("$undefined", _)), _) => Value::Undefined,
            (Some(("$number", n)), _) => Value::Num(match n.as_str() {
                Some("Infinity") => f64::INFINITY,
                Some("-Infinity") => f64::NEG_INFINITY,
                _ => f64::NAN,
            }),
            (Some(("$date", t)), _) => Value::Date(t.as_f64().unwrap_or(f64::NAN)),
            (Some((kind @ ("$set" | "$map"), Json::Array(entries))), _) => {
                let set = kind == "$set";
                let blank = vec![(Value::Undefined, Value::Undefined); entries.len()];
                let t = self.alloc(Cell::Table { set, entries: blank })?;
                for (n, e) in entries.iter().enumerate() {
                    let (k, v) = if set { (e, &Json::Null) } else { (&e[0], &e[1]) };
                    let k = self.load_value(k, None, links, &|| Link::Entry(t, n, false))?;
                    let v = if set { k.clone() } else { self.load_value(v, None, links, &|| Link::Entry(t, n, true))? };
                    self.table_mut(t)?[n] = (k, v);
                }
                Value::Table(t)
            }
            (Some(("$object", Json::Array(pair))), _) if pair.len() == 2 => {
                let o = self.alloc(Cell::Object(vec![]))?;
                let k: Rc<str> = pair[0].as_str().unwrap_or("").into();
                let v = self.load_value(&pair[1], None, links, &|| Link::Prop(o, k.clone()))?;
                self.set_prop(o, k, v)?;
                Value::Object(o)
            }
            (_, Json::Array(a)) => {
                let Value::Array(i) = self.array(vec![Value::Undefined; a.len()])? else { unreachable!() };
                for (n, j) in a.iter().enumerate() {
                    let first = match first {
                        Some(Value::Array(f)) => self.list(*f).get(n).cloned(),
                        _ => None,
                    };
                    // A function that stands here in the code.
                    if let (Some(("$same", _)), Some(f @ Value::Function(_))) = (special(j), &first) {
                        self.list_mut(i)?[n] = f.clone();
                        continue;
                    }
                    let v = self.load_value(j, first.as_ref(), links, &|| Link::Item(i, n))?;
                    self.list_mut(i)?[n] = v;
                }
                Value::Array(i)
            }
            (_, Json::Object(o)) => {
                let i = self.alloc(Cell::Object(Vec::with_capacity(o.len())))?;
                let old = match first {
                    Some(Value::Object(f)) => self.copy_props(*f)?,
                    _ => vec![],
                };
                for (k, j) in o {
                    let k: Rc<str> = k.as_str().into();
                    let first = match first {
                        Some(Value::Object(f)) => self.prop(*f, &k)?,
                        _ => None,
                    };
                    let v = self.load_value(j, first.as_ref(), links, &|| Link::Prop(i, k.clone()))?;
                    self.props_mut(i)?.push((k, v));
                }
                for (k, v) in old {
                    if matches!(v, Value::Function(_)) && !o.contains_key(&k) {
                        self.set_prop(i, k, v)?;
                    }
                }
                Value::Object(i)
            }
            _ => self.value_of(j)?,
        })
    }

    /// Carry `state` over to new code: keep what still has the same kind.
    pub fn carry(&mut self, saved: &Json) -> Res<()> {
        let (Some(Value::Object(state)), Some(saved)) = (self.global("state"), saved.as_object()) else { return Ok(()) };
        let mut links = vec![];
        for (k, j) in saved {
            let old = self.prop(state, k)?;
            let k: Rc<str> = k.as_str().into();
            if matches!(special(j), Some(("$same", _))) {
                continue;
            }
            let new = self.load_value(j, old.as_ref(), &mut links, &|| Link::Prop(state, k.clone()))?;
            if old.is_none_or(|old| crate::compatible(&old, &new)) {
                self.set_prop(state, k, new)?;
            }
        }
        self.link(links)
    }
}

/// One difference between two states of an app.
#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct Change {
    pub at: Vec<Json>,
    #[json(default, skip_serializing_if = "Json::is_null")]
    pub to: Json,
    /// It was removed, and in a list everything after it too.
    #[json(default, skip_serializing_if = "core::ops::Not::not")]
    pub gone: bool,
    /// The text there got longer, and `to` is what came at its end.
    #[json(default, skip_serializing_if = "core::ops::Not::not")]
    pub more: bool,
}

/// Shorter texts are simply written again.
const GROWS: usize = 64;

/// What turns `old` into `new`.
pub fn diff(old: &Json, new: &Json) -> Vec<Change> {
    let mut out = compare(old, new, true);
    out.iter_mut().for_each(|c| c.at.reverse());
    out
}

/// Equal, and with everything in the same order.
fn equal(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Object(a), Json::Object(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|((ka, a), (kb, b))| ka == kb && equal(a, b))
        }
        (Json::Array(a), Json::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b)),
        _ => a == b,
    }
}

/// The paths start at their end, so that each level only adds one step to them.
fn compare(old: &Json, new: &Json, top: bool) -> Vec<Change> {
    let mut out = vec![];
    let whole = |at: Vec<Json>, v: &Json| Change { at, to: v.clone(), gone: false, more: false };
    // What changed inside, one level up. Naming a long key for each of many changes
    // can take far more than the whole, so then it's the whole.
    let up = |mut inner: Vec<Change>, step: Json, v: &Json| {
        let named = step.as_str().map_or(0, str::len) * inner.len();
        if inner.len() > 1 && named > 1000 && crate::length(v, named - 1).is_some() {
            inner = vec![whole(vec![], v)];
        }
        inner.iter_mut().for_each(|c| c.at.push(step.clone()));
        inner
    };
    let size = match (old, new) {
        (Json::Object(a), Json::Object(b)) => {
            // Changes can only add at the end, so the rest must be in order.
            let kept = || a.keys().filter(|k| b.contains_key(k));
            if !kept().eq(b.keys().take(kept().count())) {
                0
            } else {
                for k in a.keys().filter(|k| !b.contains_key(k)) {
                    out.push(Change { at: vec![json!(k)], to: Json::Null, gone: true, more: false });
                }
                for (k, v) in b {
                    match a.get(k) {
                        Some(old) => out.extend(up(compare(old, v, false), json!(k), v)),
                        None => out.push(whole(vec![json!(k)], v)),
                    }
                }
                b.len()
            }
        }
        (Json::Array(a), Json::Array(b)) => {
            for (n, v) in b.iter().enumerate() {
                match a.get(n) {
                    Some(old) => out.extend(up(compare(old, v, false), json!(n), v)),
                    None => out.push(whole(vec![json!(n)], v)),
                }
            }
            if b.len() < a.len() {
                out.push(Change { at: vec![json!(b.len())], to: Json::Null, gone: true, more: false });
            }
            b.len()
        }
        _ if equal(old, new) => return out,
        (Json::String(a), Json::String(b)) if a.len() >= GROWS && b.starts_with(a.as_str()) => {
            return vec![Change { at: vec![], to: json!(b[a.len()..]), gone: false, more: true }];
        }
        _ => 0,
    };
    // When most of it changed, the whole is shorter. At the top, name each variable.
    if size == 0 && !equal(old, new) || (out.len() > 3 && out.len() > size / 2 && !top) {
        return vec![whole(vec![], new)];
    }
    out
}

/// Fold changes in. Those that don't fit are ignored.
pub fn apply(state: &mut Json, changes: &[Change]) {
    for c in changes {
        let Some((last, path)) = c.at.split_last() else {
            *state = c.to.clone();
            continue;
        };
        let mut place = Some(&mut *state);
        for step in path {
            place = place.and_then(|p| match step {
                Json::String(k) => p.get_mut(k.as_str()),
                n => p.get_mut(n.as_u64().unwrap_or(u64::MAX) as usize),
            });
        }
        if c.more {
            let text = place.and_then(|p| match last {
                Json::String(k) => p.get_mut(k.as_str()),
                n => p.get_mut(n.as_u64().unwrap_or(u64::MAX) as usize),
            });
            if let (Some(Json::String(s)), Some(more)) = (text, c.to.as_str()) {
                s.push_str(more);
            }
            continue;
        }
        match (place, last) {
            (Some(Json::Object(o)), Json::String(k)) if c.gone => drop(o.remove(k)),
            (Some(Json::Object(o)), Json::String(k)) => drop(o.insert(k.clone(), c.to.clone())),
            (Some(Json::Array(a)), Json::Number(n)) => {
                let n = n.as_u64().unwrap_or(u64::MAX) as usize;
                if c.gone {
                    a.truncate(n);
                } else if n < a.len() {
                    a[n] = c.to.clone();
                } else if n == a.len() {
                    a.push(c.to.clone());
                }
            }
            _ => {}
        }
    }
}

/// Whether the path leads to something in `state`, or to a new place right next to it.
pub fn fits(state: &Json, at: &[Json]) -> bool {
    let mut place = state;
    for (i, step) in at.iter().enumerate() {
        let last = i + 1 == at.len();
        place = match (place, step) {
            (Json::Object(o), Json::String(k)) => match o.get(k) {
                Some(v) => v,
                None => return last && i > 0,
            },
            (Json::Array(a), Json::Number(n)) => match n.as_u64() {
                Some(n) if (n as usize) < a.len() => &a[n as usize],
                Some(n) => return last && n as usize == a.len(),
                None => return false,
            },
            _ => return false,
        };
    }
    !at.is_empty()
}
