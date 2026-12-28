//! Runs the app language. Every call has a budget of steps, memory and depth,
//! so no app can hang or exhaust the machine. A machine lives for one input, so
//! nothing needs collecting.
use crate::{
    lib_calls::is_native,
    parse::{Arg, Block, Expr, Function, Key, Kind, Many, Names, Pattern, Prop, Slot, Stmt, StmtKind, Sym},
};
use alloc::{format, rc::Rc, string::String, vec, vec::Vec};

/// Values one call may nest: calls, blocks and expressions.
const MAX_DEPTH: u32 = 1500;
/// Bytes one call may allocate.
const MAX_ALLOC: usize = 48 << 20;
pub const MAX_LIST: usize = 100_000;
pub const MAX_STR: usize = 1 << 20;

#[derive(Clone, Debug)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Object(u32),
    Array(u32),
    Function(u32),
    /// A Set or Map.
    Table(u32),
    /// Milliseconds since 1970.
    Date(f64),
    /// A built-in function or group of them, by its full name.
    Native(&'static str),
}

pub enum Cell {
    Object(Vec<(Rc<str>, Value)>),
    Array(Vec<Value>),
    Function { code: Rc<Function>, scope: u32, this: Option<Value> },
    Table { set: bool, entries: Vec<(Value, Value)> },
    Scope { vars: Vec<Var>, parent: Option<u32> },
}

pub struct Var {
    name: Sym,
    pub value: Value,
    constant: bool,
}

pub enum Error {
    /// Something the app can catch.
    Thrown(Value, u32),
    /// Over a limit. Nothing catches this.
    Stop(String, u32),
}
pub type Res<T> = core::result::Result<T, Error>;

enum Flow {
    Next,
    Break(Option<Sym>),
    Continue(Option<Sym>),
    Return(Value),
}

/// What a loop does after a round.
enum Round {
    On,
    Done,
    Leave(Flow),
}

fn round(f: Flow, label: Option<Sym>) -> Round {
    match f {
        Flow::Next | Flow::Continue(None) => Round::On,
        Flow::Break(None) => Round::Done,
        Flow::Continue(l) if l == label => Round::On,
        Flow::Break(l) if l == label => Round::Done,
        other => Round::Leave(other),
    }
}

/// What the machine offers to a running app.
pub trait Host {
    fn now(&self) -> u64;
    fn read(&self, path: &str) -> Option<String>;
    fn files(&self) -> Vec<String>;
    /// Hears how many steps code took, also when it failed. Who doesn't count them says why.
    fn spent(&self, steps: u64);
}

pub struct Machine<'h> {
    pub names: Rc<Names>,
    pub cells: Vec<Cell>,
    /// The scope of the top level.
    globals: u32,
    /// Where each name is at the top level, plus one: large code has very many.
    places: Vec<u32>,
    pub steps: u64,
    granted: u64,
    /// Steps taken before the last refill.
    spent: u64,
    allocated: usize,
    depth: u32,
    pub line: u32,
    pub random: u64,
    /// Commands the app gave during this call.
    pub commands: Vec<serde_json::Value>,
    /// And how much memory they may take.
    pub most_commands: (usize, usize),
    pub given: usize,
    /// What it printed, for whoever is trying it out.
    pub printed: String,
    pub host: &'h dyn Host,
    /// `view()` is running, which only looks.
    pub looking: bool,
    /// For each cell that was there before this input, whether it changed.
    pub touched: Vec<bool>,
    /// Scopes before this one are gone after this input.
    old_scopes: u32,
    this: Sym,
    /// The `?.` chain being evaluated has met nothing.
    cut_short: bool,
}

/// A text that is being put together. It's paid for before it grows, and never
/// gets longer than a text may be, so nothing can build a huge one by mistake.
#[derive(Default)]
pub struct Text(String);
impl Text {
    pub fn add(&mut self, m: &mut Machine, s: &str) -> Res<()> {
        if self.0.len() + s.len() > MAX_STR {
            return m.stop("that text is too long");
        }
        m.charge(s.len())?;
        self.0.push_str(s);
        Ok(())
    }
    /// The same, for any value.
    pub fn write(&mut self, m: &mut Machine, v: &Value) -> Res<()> {
        let s = m.text(v)?;
        self.add(m, &s)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn done(self) -> Value {
        Value::Str(self.0.into())
    }
}
impl core::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

/// How the language writes a number.
pub fn number(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if n == 0.0 {
        "0".into()
    } else if !(1e-6..1e21).contains(&n.abs()) {
        let s = format!("{n:e}");
        if s.contains("e-") { s } else { s.replace('e', "e+") }
    } else {
        format!("{n}")
    }
}

pub fn int32(n: f64) -> i32 {
    if !n.is_finite() {
        return 0;
    }
    let m = libm::fmod(libm::trunc(n), 4294967296.0);
    (if m < 0.0 { m + 4294967296.0 } else { m }) as u32 as i32
}

impl Drop for Machine<'_> {
    fn drop(&mut self) {
        self.host.spent(self.spent + self.granted - self.steps);
    }
}

impl<'h> Machine<'h> {
    pub fn new(names: Rc<Names>, host: &'h dyn Host, random: u64) -> Self {
        Machine {
            this: names.find("this").unwrap_or(Sym::MAX),
            places: vec![0; names.list.len()],
            names,
            cells: vec![Cell::Scope { vars: vec![], parent: None }],
            globals: 0,
            steps: 0,
            granted: 0,
            spent: 0,
            allocated: 0,
            depth: 0,
            line: 0,
            random,
            commands: vec![],
            most_commands: (20, crate::GIVEN),
            given: 0,
            printed: String::new(),
            host,
            looking: false,
            touched: vec![],
            old_scopes: 0,
            cut_short: false,
        }
    }

    /// Steps for the next part of the work.
    pub fn refill(&mut self, steps: u64) {
        self.spent += self.granted - self.steps;
        (self.steps, self.granted) = (steps, steps);
    }

    /// Everything that exists now was there before the input.
    pub fn settle(&mut self) {
        self.touched = vec![false; self.cells.len()];
        self.old_scopes = self.cells.len() as u32;
        self.allocated = 0;
        self.unsay();
        self.printed.clear();
    }

    /// As if no command had been given.
    pub fn unsay(&mut self) {
        self.commands.clear();
        self.given = 0;
    }

    /// `view()` is done, and what it left behind is only good for this input.
    pub fn looked(&mut self) {
        self.looking = false;
        self.old_scopes = self.cells.len() as u32;
    }

    pub fn changed(&self) -> bool {
        self.touched.iter().any(|t| *t)
    }

    /// Something in this cell is about to change.
    fn touch(&mut self, i: u32) -> Res<()> {
        if let Some(t) = self.touched.get_mut(i as usize) {
            if self.looking {
                return self.throw("view() only shows things, so it can't change them. Do that in tick, key, event or a button's action, or work on a copy, as in [...list].sort()");
            }
            *t = true;
        }
        Ok(())
    }

    /// The top-level variables in order: name, value, and whether it's constant.
    pub fn globals(&self) -> Vec<(Rc<str>, Value, bool)> {
        let Cell::Scope { vars, .. } = &self.cells[self.globals as usize] else { return vec![] };
        vars.iter().map(|v| (self.names.list[v.name as usize].clone(), v.value.clone(), v.constant)).collect()
    }
    pub fn set_global(&mut self, n: usize, v: Value) {
        self.vars(self.globals)[n].value = v;
    }

    pub fn stop<T>(&self, why: &str) -> Res<T> {
        Err(Error::Stop(why.into(), self.line))
    }

    pub fn throw<T>(&mut self, why: &str) -> Res<T> {
        // It may have a long name in it, and finding the words takes a while.
        self.charge(why.len())?;
        self.work(10)?;
        let message = Value::Str(why.into());
        let e = self.alloc(Cell::Object(vec![("name".into(), Value::Str("Error".into())), ("message".into(), message)]))?;
        Err(Error::Thrown(Value::Object(e), self.line))
    }

    /// Count work, so that built-ins on large values cost what they should.
    pub fn work(&mut self, n: usize) -> Res<()> {
        let n = n as u64;
        if self.steps < n {
            self.steps = 0;
            return self.stop("this took too long: do less work at once, or check for an endless loop");
        }
        self.steps -= n;
        Ok(())
    }

    pub fn charge(&mut self, bytes: usize) -> Res<()> {
        self.hold(bytes)?;
        self.work(bytes / 64)
    }

    /// Count memory for which the work is paid elsewhere.
    pub fn hold(&mut self, bytes: usize) -> Res<()> {
        self.allocated += bytes;
        if self.allocated > MAX_ALLOC {
            return self.stop("this used too much memory");
        }
        Ok(())
    }

    /// How much memory was counted so far.
    pub fn held(&self) -> usize {
        self.allocated
    }

    pub fn alloc(&mut self, c: Cell) -> Res<u32> {
        let size = 64
            + match &c {
                Cell::Object(p) => p.len() * 48,
                Cell::Array(a) => a.len() * 32,
                Cell::Table { entries, .. } => entries.len() * 64,
                Cell::Scope { vars, .. } => vars.len() * 48,
                _ => 0,
            };
        self.charge(size)?;
        self.cells.push(c);
        Ok(self.cells.len() as u32 - 1)
    }

    // Values.

    pub fn string(&mut self, s: &str) -> Res<Value> {
        self.charge(s.len())?;
        if s.len() > MAX_STR {
            return self.stop("that text is too long");
        }
        Ok(Value::Str(s.into()))
    }
    pub fn array(&mut self, a: Vec<Value>) -> Res<Value> {
        if a.len() > MAX_LIST {
            return self.stop("that list is too long");
        }
        Ok(Value::Array(self.alloc(Cell::Array(a))?))
    }
    pub fn object(&mut self, props: Vec<(Rc<str>, Value)>) -> Res<Value> {
        Ok(Value::Object(self.alloc(Cell::Object(props))?))
    }
    pub fn list(&self, i: u32) -> &Vec<Value> {
        match &self.cells[i as usize] {
            Cell::Array(a) => a,
            _ => unreachable!(),
        }
    }
    /// A copy of a list, for code that may change the list while it's used.
    pub fn copy_list(&mut self, i: u32) -> Res<Vec<Value>> {
        self.charge(self.list(i).len() * 32)?;
        Ok(self.list(i).to_vec())
    }
    pub fn copy_props(&mut self, i: u32) -> Res<Vec<(Rc<str>, Value)>> {
        self.charge(self.props(i).len() * 48)?;
        Ok(self.props(i).to_vec())
    }
    pub fn copy_table(&mut self, i: u32) -> Res<(bool, Vec<(Value, Value)>)> {
        let len = self.table(i).1.len();
        self.charge(len * 64)?;
        let (set, entries) = self.table(i);
        Ok((set, entries.clone()))
    }
    pub fn list_mut(&mut self, i: u32) -> Res<&mut Vec<Value>> {
        self.touch(i)?;
        match &mut self.cells[i as usize] {
            Cell::Array(a) => Ok(a),
            _ => unreachable!(),
        }
    }
    pub fn props(&self, i: u32) -> &Vec<(Rc<str>, Value)> {
        match &self.cells[i as usize] {
            Cell::Object(p) => p,
            _ => unreachable!(),
        }
    }
    pub fn props_mut(&mut self, i: u32) -> Res<&mut Vec<(Rc<str>, Value)>> {
        self.touch(i)?;
        match &mut self.cells[i as usize] {
            Cell::Object(p) => Ok(p),
            _ => unreachable!(),
        }
    }
    pub fn table(&mut self, i: u32) -> (bool, &mut Vec<(Value, Value)>) {
        match &mut self.cells[i as usize] {
            Cell::Table { set, entries } => (*set, entries),
            _ => unreachable!(),
        }
    }

    pub fn table_mut(&mut self, i: u32) -> Res<&mut Vec<(Value, Value)>> {
        self.touch(i)?;
        Ok(self.table(i).1)
    }

    /// Where a property is.
    fn place_of(&mut self, i: u32, name: &str) -> Res<Option<usize>> {
        let props = self.props(i);
        // Long names of the same length may differ only at the end.
        let long = name.len() / 64;
        let alike = if long > 0 { props.iter().filter(|(k, _)| k.len() == name.len()).count() } else { 0 };
        self.work(self.props(i).len() / 16 + alike * long)?;
        Ok(self.props(i).iter().position(|(k, _)| **k == *name))
    }

    pub fn prop(&mut self, i: u32, name: &str) -> Res<Option<Value>> {
        let at = self.place_of(i, name)?;
        Ok(at.map(|at| self.props(i)[at].1.clone()))
    }

    pub fn set_prop(&mut self, i: u32, name: Rc<str>, v: Value) -> Res<()> {
        let at = self.place_of(i, &name)?;
        if at.is_none() {
            self.charge(48)?;
        }
        let props = self.props_mut(i)?;
        match at {
            Some(at) => props[at].1 = v,
            None => props.push((name, v)),
        }
        Ok(())
    }

    fn delete_prop(&mut self, i: u32, name: &str) -> Res<()> {
        // Also moves the ones after it.
        self.work(self.props(i).len() / 16)?;
        let at = self.place_of(i, name)?;
        let props = self.props_mut(i)?;
        if let Some(at) = at {
            props.remove(at);
        }
        Ok(())
    }

    pub fn truthy(v: &Value) -> bool {
        match v {
            Value::Undefined | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty(),
            _ => true,
        }
    }

    /// The number that this is. Reading it from a text is paid for, by how long it is.
    pub fn num(&mut self, v: &Value) -> Res<f64> {
        Ok(match v {
            Value::Num(n) | Value::Date(n) => *n,
            Value::Bool(b) => *b as u8 as f64,
            Value::Null => 0.0,
            Value::Str(s) => {
                // Nobody writes a longer number, and reading one takes a while.
                if s.len() > 400 {
                    return Ok(f64::NAN);
                }
                self.work(s.len() / 8)?;
                let s = s.trim();
                if let Some(h) = s.strip_prefix("0x") {
                    return Ok(u64::from_str_radix(h, 16).map_or(f64::NAN, |n| n as f64));
                }
                if s.is_empty() {
                    0.0
                } else if s.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) && !s.contains("inf") && !s.contains("nan") {
                    s.parse().unwrap_or(f64::NAN)
                } else {
                    f64::NAN
                }
            }
            _ => f64::NAN,
        })
    }

    pub fn text(&mut self, v: &Value) -> Res<Rc<str>> {
        if let Value::Str(s) = v {
            return Ok(s.clone());
        }
        let mut out = Text::default();
        self.write(v, &mut out, 0)?;
        // Whoever asked goes over it, as with one that was a text before.
        self.work(out.0.len() / 16)?;
        Ok(out.0.into())
    }

    fn write(&mut self, v: &Value, out: &mut Text, depth: u32) -> Res<()> {
        self.work(1)?;
        match v {
            Value::Undefined => out.add(self, "undefined")?,
            Value::Null => out.add(self, "null")?,
            Value::Bool(b) => out.add(self, if *b { "true" } else { "false" })?,
            Value::Num(n) => {
                self.work(3)?;
                out.add(self, &number(*n))?;
            }
            Value::Str(s) => out.add(self, s)?,
            Value::Array(i) => {
                if depth > 20 {
                    return self.throw("this list contains itself");
                }
                for (n, v) in self.copy_list(*i)?.iter().enumerate() {
                    if n > 0 {
                        out.add(self, ",")?;
                    }
                    if !matches!(v, Value::Undefined | Value::Null) {
                        self.write(v, out, depth + 1)?;
                    }
                }
            }
            Value::Object(i) => match (self.prop(*i, "name")?, self.prop(*i, "message")?) {
                (Some(Value::Str(n)), Some(Value::Str(m))) if *n == *"Error" => {
                    out.add(self, "Error: ")?;
                    out.add(self, &m)?
                }
                _ => out.add(self, "[object Object]")?,
            },
            Value::Table(_) => out.add(self, "[object]")?,
            Value::Date(t) => out.add(self, &crate::lib_calls::iso(*t))?,
            Value::Function(_) | Value::Native(_) => out.add(self, "[function]")?,
        }
        Ok(())
    }

    /// The same, counting what it takes to compare a long text.
    pub fn equal(&mut self, a: &Value, b: &Value) -> Res<bool> {
        self.comparing(a, 1)?;
        Ok(Self::same(a, b))
    }
    /// Pays for comparing this with so many others.
    pub fn comparing(&mut self, a: &Value, times: usize) -> Res<()> {
        match a {
            Value::Str(s) => self.work(s.len() / 64 * times),
            _ => Ok(()),
        }
    }

    pub fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) | (Value::Date(a), Value::Date(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Object(a), Value::Object(b))
            | (Value::Array(a), Value::Array(b))
            | (Value::Function(a), Value::Function(b))
            | (Value::Table(a), Value::Table(b)) => a == b,
            (Value::Native(a), Value::Native(b)) => a == b,
            _ => false,
        }
    }

    fn loosely(&mut self, a: &Value, b: &Value) -> Res<bool> {
        use Value::*;
        Ok(match (a, b) {
            (Undefined | Null, Undefined | Null) => true,
            (Undefined | Null, _) | (_, Undefined | Null) => false,
            (Num(_) | Bool(_), Num(_) | Bool(_) | Str(_)) | (Str(_), Num(_) | Bool(_)) => self.num(a)? == self.num(b)?,
            (Array(_) | Object(_), Str(_) | Num(_)) | (Str(_) | Num(_), Array(_) | Object(_)) => {
                let (a, b) = (Value::Str(self.text(a)?), Value::Str(self.text(b)?));
                self.equal(&a, &b)?
            }
            _ => self.equal(a, b)?,
        })
    }

    pub fn kind(v: &Value) -> &'static str {
        match v {
            Value::Undefined => "undefined",
            Value::Bool(_) => "boolean",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Function(_) => "function",
            Value::Native(n) if n.contains('.') || n.starts_with(char::is_lowercase) => "function",
            _ => "object",
        }
    }

    // Variables.

    fn scope(&mut self, parent: u32) -> Res<u32> {
        self.alloc(Cell::Scope { vars: vec![], parent: Some(parent) })
    }

    fn vars(&mut self, scope: u32) -> &mut Vec<Var> {
        match &mut self.cells[scope as usize] {
            Cell::Scope { vars, .. } => vars,
            _ => unreachable!(),
        }
    }

    fn define(&mut self, scope: u32, name: Sym, value: Value, constant: bool) -> Res<()> {
        let top = scope == self.globals;
        let at = match self.places.get(name as usize) {
            Some(at) if top => (*at as usize).checked_sub(1),
            _ => self.vars(scope).iter().position(|v| v.name == name),
        };
        let vars = self.vars(scope);
        let many = vars.len();
        if let Some(at) = at {
            vars[at] = Var { name, value, constant };
        } else {
            vars.push(Var { name, value, constant });
            self.charge(48)?;
            if let Some(at) = self.places.get_mut(name as usize).filter(|_| top) {
                *at = many as u32 + 1;
            }
        }
        self.work(if top { 0 } else { many / 32 })
    }

    fn find(&mut self, scope: u32, name: Sym) -> Option<&mut Var> {
        self.find_in(scope, name).map(|(_, v)| v)
    }

    /// A variable and the scope it's in.
    fn find_in(&mut self, mut scope: u32, name: Sym) -> Option<(u32, &mut Var)> {
        for depth in 1u64.. {
            // Now and then for blocks in blocks in blocks.
            self.steps = self.steps.saturating_sub((depth % 16 == 0) as u64);
            let Cell::Scope { vars, parent } = &self.cells[scope as usize] else { return None };
            let at = if scope == self.globals {
                (self.places.get(name as usize).copied().unwrap_or(0) as usize).checked_sub(1)
            } else {
                let at = vars.iter().position(|v| v.name == name);
                self.steps = self.steps.saturating_sub(at.unwrap_or(vars.len()) as u64 / 32);
                at
            };
            if let Some(i) = at {
                return self.vars(scope).get_mut(i).map(|v| (scope, v));
            }
            scope = (*parent)?;
        }
        None
    }

    pub fn global(&mut self, name: &str) -> Option<Value> {
        let s = self.names.find(name)?;
        self.find(self.globals, s).map(|v| v.value.clone())
    }

    fn lookup(&mut self, scope: u32, name: Sym) -> Res<Value> {
        if let Some(v) = self.find(scope, name) {
            return Ok(v.value.clone());
        }
        let n = self.names.list[name as usize].clone();
        if let Some(native) = is_native("", &n) {
            return Ok(match native {
                "NaN" => Value::Num(f64::NAN),
                "Infinity" => Value::Num(f64::INFINITY),
                n => Value::Native(n),
            });
        }
        let hint = match &*n {
            "this" => return Ok(Value::Undefined),
            "setInterval" | "setTimeout" | "requestAnimationFrame" => ": define function tick() and set `every` instead",
            "document" | "window" | "alert" => ": there is no web page here, so return components from view()",
            "localStorage" => ": keep data in `state`, which is saved by itself",
            "fetch" => ": use os({do: \"web.request\", …}) and event(e) instead",
            _ => "",
        };
        self.throw(&format!("{n} isn't defined{hint}"))
    }

    fn assign_var(&mut self, scope: u32, name: Sym, value: Value) -> Res<()> {
        let n = self.names.list[name as usize].clone();
        let (globals, old) = (self.globals, self.old_scopes);
        match self.find_in(scope, name) {
            Some((_, v)) if v.constant => self.throw(&format!("{n} is const, so it can't change")),
            Some((at, _)) if at != globals && at < old => {
                self.throw(&format!("{n} is inside a function that is done, so it isn't kept. Declare it at the top level instead"))
            }
            Some((at, _)) => {
                self.touch(at)?;
                if let Some(v) = self.find(at, name) {
                    v.value = value;
                }
                Ok(())
            }
            None => self.throw(&format!("{n} isn't defined")),
        }
    }

    // Running.

    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        if self.depth >= MAX_DEPTH {
            return self.stop("functions call each other too deeply");
        }
        self.depth += 1;
        let out = f(self);
        self.depth -= 1;
        out
    }

    pub fn program(&mut self, code: &[Stmt]) -> Res<()> {
        let g = self.globals;
        self.hoist(code, g)?;
        for s in code {
            self.statement(s, g)?;
        }
        Ok(())
    }

    /// Functions can be used before the line that defines them.
    fn hoist(&mut self, code: &[Stmt], scope: u32) -> Res<()> {
        for s in code {
            if let StmtKind::Function(name, f) = &s.kind {
                let f = self.alloc(Cell::Function { code: f.clone(), scope, this: None })?;
                self.define(scope, *name, Value::Function(f), false)?;
            }
        }
        Ok(())
    }

    fn body(&mut self, code: &Many<Stmt>, scope: u32) -> Res<Flow> {
        let code = code.paid(self)?;
        self.hoist(code, scope)?;
        for s in code {
            match self.statement(s, scope)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn block(&mut self, b: &Block, scope: u32) -> Res<Flow> {
        let scope = if b.scoped { self.scope(scope)? } else { scope };
        self.body(&b.body, scope)
    }

    fn statement(&mut self, s: &Stmt, scope: u32) -> Res<Flow> {
        self.line = s.line;
        self.work(1)?;
        self.deeper(|m| m.statement_inner(s, scope))
    }

    fn statement_inner(&mut self, s: &Stmt, scope: u32) -> Res<Flow> {
        match &s.kind {
            StmtKind::Expr(e) => {
                self.eval(e, scope)?;
            }
            StmtKind::Declare { constant, items } => {
                for (to, value) in items.paid(self)? {
                    let v = match value {
                        Some(e) => self.eval(e, scope)?,
                        None => Value::Undefined,
                    };
                    self.bind(to, v, scope, Some(*constant))?;
                }
            }
            StmtKind::Function(..) | StmtKind::Empty => {}
            StmtKind::Return(e) => {
                return Ok(Flow::Return(match e {
                    Some(e) => self.eval(e, scope)?,
                    None => Value::Undefined,
                }))
            }
            StmtKind::If(test, yes, no) => {
                if Self::truthy(&self.eval(test, scope)?) {
                    return self.statement(yes, scope);
                } else if let Some(no) = no {
                    return self.statement(no, scope);
                }
            }
            StmtKind::Block(b) => return self.block(b, scope),
            StmtKind::For { init, test, step, body, label, captures } => {
                let mut scope = self.scope(scope)?;
                if let Some(i) = init {
                    self.statement(i, scope)?;
                }
                loop {
                    self.work(1)?;
                    if let Some(t) = test {
                        if !Self::truthy(&self.eval(t, scope)?) {
                            break;
                        }
                    }
                    match round(self.statement(body, scope)?, *label) {
                        Round::On => {}
                        Round::Done => break,
                        Round::Leave(out) => return Ok(out),
                    }
                    if *captures {
                        let Cell::Scope { vars, parent } = &self.cells[scope as usize] else { unreachable!() };
                        let vars = vars.iter().map(|v| Var { name: v.name, value: v.value.clone(), constant: v.constant });
                        let next = Cell::Scope { vars: vars.collect(), parent: *parent };
                        scope = self.alloc(next)?;
                    }
                    if let Some(s) = step {
                        self.eval(s, scope)?;
                    }
                }
            }
            StmtKind::ForEach { to, constant, keys, list, body, label } => {
                let list = self.eval(list, scope)?;
                let items = if *keys { self.keys(&list)? } else { self.items(&list)? };
                for v in items {
                    let scope = self.scope(scope)?;
                    self.bind(to, v, scope, Some(*constant))?;
                    match round(self.statement(body, scope)?, *label) {
                        Round::On => {}
                        Round::Done => break,
                        Round::Leave(out) => return Ok(out),
                    }
                }
            }
            StmtKind::While { test, body, first, label } => {
                let mut skip = *first;
                loop {
                    self.work(1)?;
                    if !core::mem::take(&mut skip) && !Self::truthy(&self.eval(test, scope)?) {
                        break;
                    }
                    match round(self.statement(body, scope)?, *label) {
                        Round::On => {}
                        Round::Done => break,
                        Round::Leave(out) => return Ok(out),
                    }
                }
            }
            StmtKind::Break(l) => return Ok(Flow::Break(*l)),
            StmtKind::Continue(l) => return Ok(Flow::Continue(*l)),
            StmtKind::Switch(value, cases) => {
                let cases = cases.paid(self)?;
                let value = self.eval(value, scope)?;
                let mut start = None;
                for (i, (test, _)) in cases.iter().enumerate() {
                    if let Some(t) = test {
                        let test = self.eval(t, scope)?;
                        if self.equal(&test, &value)? {
                            start = Some(i);
                            break;
                        }
                    }
                }
                let Some(start) = start.or_else(|| cases.iter().position(|(t, _)| t.is_none())) else { return Ok(Flow::Next) };
                let scope = self.scope(scope)?;
                for (_, code) in &cases[start..] {
                    match self.body(code, scope)? {
                        Flow::Next => {}
                        Flow::Break(None) => return Ok(Flow::Next),
                        other => return Ok(other),
                    }
                }
            }
            StmtKind::Try { body, catch, finally } => {
                let depth = self.depth;
                let mut out = self.block(body, scope);
                if let (Err(Error::Thrown(e, _)), Some((name, code))) = (&out, catch) {
                    self.depth = depth;
                    let e = e.clone();
                    let scope = self.scope(scope)?;
                    out = match name {
                        Some(p) => self.bind(p, e, scope, Some(false)).and_then(|_| self.block(code, scope)),
                        None => self.block(code, scope),
                    };
                }
                if let (Some(f), false) = (finally, matches!(out, Err(Error::Stop(..)))) {
                    self.depth = depth;
                    match self.block(f, scope)? {
                        Flow::Next => {}
                        other => return Ok(other),
                    }
                }
                return out;
            }
            StmtKind::Throw(e) => {
                let v = self.eval(e, scope)?;
                return Err(Error::Thrown(v, s.line));
            }
        }
        Ok(Flow::Next)
    }

    /// Everything `for … of` and `...` go through.
    pub fn items(&mut self, v: &Value) -> Res<Vec<Value>> {
        Ok(match v {
            Value::Array(i) => {
                self.work(self.list(*i).len())?;
                self.copy_list(*i)?
            }
            Value::Str(s) => {
                self.charge(s.len() * 32)?;
                self.work(s.len())?;
                s.chars().map(letter).collect()
            }
            Value::Table(i) => {
                let (set, entries) = self.copy_table(*i)?;
                self.work(entries.len())?;
                if set {
                    entries.into_iter().map(|(k, _)| k).collect()
                } else {
                    entries.into_iter().map(|(k, v)| self.array(vec![k, v])).collect::<Res<_>>()?
                }
            }
            other => {
                let what = Self::kind(other);
                return self.throw(&format!("this is {what}, not a list"));
            }
        })
    }

    pub fn keys(&mut self, v: &Value) -> Res<Vec<Value>> {
        let len = match v {
            Value::Object(i) => self.props(*i).len(),
            Value::Array(i) => self.list(*i).len(),
            Value::Undefined | Value::Null => return self.throw("there is no object here"),
            _ => 0,
        };
        self.charge(len * 40)?;
        self.work(len)?;
        Ok(match v {
            Value::Object(i) => self.props(*i).iter().map(|(k, _)| Value::Str(k.clone())).collect(),
            _ => (0..len).map(|n| Value::Str(format!("{n}").into())).collect(),
        })
    }

    /// Give `value` to a pattern: new variables if `declare` says so, else existing places.
    fn bind(&mut self, to: &Pattern, value: Value, scope: u32, declare: Option<bool>) -> Res<()> {
        match to {
            Pattern::Name(s) => match declare {
                Some(constant) => self.define(scope, *s, value, constant),
                None => self.assign_var(scope, *s, value),
            },
            Pattern::Place(e) => {
                let (of, key) = self.place(e, scope)?;
                self.set(&of, &key, value)
            }
            Pattern::Array(slots, rest) => {
                let slots = slots.paid(self)?;
                let items = self.items(&value)?;
                for (i, slot) in slots.iter().enumerate() {
                    if let Some(s) = slot {
                        self.bind_slot(s, items.get(i).cloned().unwrap_or(Value::Undefined), scope, declare)?;
                    }
                }
                if let Some(r) = rest {
                    let left = self.array(items.into_iter().skip(slots.len()).collect())?;
                    self.bind(r, left, scope, declare)?;
                }
                Ok(())
            }
            Pattern::Object(slots, rest) => {
                if matches!(value, Value::Undefined | Value::Null) {
                    return self.throw("can't take properties from nothing");
                }
                let mut used = vec![];
                for (key, slot) in slots.paid(self)? {
                    let key = self.key(key, scope)?;
                    let v = self.get(&value, &Value::Str(key.clone()))?;
                    used.push(key);
                    self.bind_slot(slot, v, scope, declare)?;
                }
                if let (Some(r), Value::Object(i)) = (rest, &value) {
                    // Each is compared with each that was taken.
                    let taken: usize = used.iter().map(|k| 1 + k.len() / 64).sum();
                    self.work(self.props(*i).len() * taken / 4)?;
                    let left = self.props(*i).iter().filter(|(k, _)| !used.contains(k)).cloned().collect();
                    let left = self.object(left)?;
                    self.bind(&Pattern::Name(*r), left, scope, declare)?;
                }
                Ok(())
            }
        }
    }

    fn bind_slot(&mut self, s: &Slot, v: Value, scope: u32, declare: Option<bool>) -> Res<()> {
        let v = match (&v, &s.default) {
            (Value::Undefined, Some(d)) => self.eval(d, scope)?,
            _ => v,
        };
        self.bind(&s.to, v, scope, declare)
    }

    fn key(&mut self, k: &Key, scope: u32) -> Res<Rc<str>> {
        match k {
            Key::Name(n) => Ok(n.clone()),
            Key::Computed(e) => {
                let v = self.eval(e, scope)?;
                self.text(&v)
            }
        }
    }

    /// The object and key an assignment goes to.
    fn place(&mut self, e: &Expr, scope: u32) -> Res<(Value, Value)> {
        match &e.kind {
            Kind::Member(of, name, _) => Ok((self.eval(of, scope)?, Value::Str(name.clone()))),
            Kind::Index(of, i, _) => Ok((self.eval(of, scope)?, self.eval(i, scope)?)),
            _ => unreachable!(),
        }
    }

    pub fn get(&mut self, of: &Value, key: &Value) -> Res<Value> {
        if let (Value::Array(i), Value::Num(n)) = (of, key) {
            let at = *n as usize;
            return Ok(if at as f64 == *n { self.list(*i).get(at).cloned().unwrap_or(Value::Undefined) } else { Value::Undefined });
        }
        let name = self.text(key)?;
        self.work(name.len() / 16)?;
        let index = || name.parse::<usize>().ok();
        Ok(match of {
            Value::Object(i) => {
                self.prop(*i, &name)?.unwrap_or(Value::Undefined)
            }
            Value::Array(i) if *name == *"length" => Value::Num(self.list(*i).len() as f64),
            Value::Array(i) => index().and_then(|n| self.list(*i).get(n).cloned()).unwrap_or(Value::Undefined),
            Value::Str(s) if *name == *"length" => {
                self.work(s.len() / 64)?;
                Value::Num(if s.is_ascii() { s.len() } else { s.chars().count() } as f64)
            }
            Value::Str(s) => match index() {
                Some(n) => {
                    self.work(s.len() / 64)?;
                    let c = if s.is_ascii() { s.as_bytes().get(n).map(|b| *b as char) } else { s.chars().nth(n) };
                    c.map_or(Value::Undefined, letter)
                }
                None => Value::Undefined,
            },
            Value::Table(i) if *name == *"size" => Value::Num(self.table(*i).1.len() as f64),
            Value::Native("Math") => match &*name {
                "PI" => Value::Num(core::f64::consts::PI),
                "E" => Value::Num(core::f64::consts::E),
                "SQRT2" => Value::Num(core::f64::consts::SQRT_2),
                _ => is_native("Math", &name).map_or(Value::Undefined, Value::Native),
            },
            Value::Native("Number") if *name == *"MAX_SAFE_INTEGER" => Value::Num(9007199254740991.0),
            Value::Native("Number") if *name == *"MIN_SAFE_INTEGER" => Value::Num(-9007199254740991.0),
            Value::Native("Number") if *name == *"MAX_VALUE" => Value::Num(f64::MAX),
            Value::Native("Number") if *name == *"EPSILON" => Value::Num(f64::EPSILON),
            Value::Native(group) => is_native(group, &name).map_or(Value::Undefined, Value::Native),
            Value::Undefined | Value::Null => {
                let what = if matches!(of, Value::Null) { "null" } else { "undefined" };
                return self.throw(&format!("can't read {name} of {what}"));
            }
            _ => Value::Undefined,
        })
    }

    fn set(&mut self, of: &Value, key: &Value, v: Value) -> Res<()> {
        match of {
            Value::Array(i) => {
                let n = match key {
                    Value::Num(n) => *n,
                    Value::Str(s) if **s == *"length" => {
                        let len = self.num(&v)?.clamp(0.0, MAX_LIST as f64) as usize;
                        self.charge(len * 32)?;
                        self.list_mut(*i)?.resize(len, Value::Undefined);
                        return Ok(());
                    }
                    k => self.num(k)?,
                };
                if n < 0.0 || libm::floor(n) != n || n >= MAX_LIST as f64 {
                    let n = number(n);
                    return self.throw(&format!("a list has no place {n}"));
                }
                let (n, len) = (n as usize, self.list(*i).len());
                if n >= len {
                    self.charge((n + 1 - len) * 32)?;
                    self.list_mut(*i)?.resize(n + 1, Value::Undefined);
                }
                self.list_mut(*i)?[n] = v;
                Ok(())
            }
            Value::Object(i) => {
                let name = self.text(key)?;
                self.set_prop(*i, name, v)
            }
            other => {
                let (what, name) = (Self::kind(other), self.text(key)?);
                self.throw(&format!("can't set {name} of {what}"))
            }
        }
    }

    pub fn eval(&mut self, e: &Expr, scope: u32) -> Res<Value> {
        self.work(1)?;
        // Leaves, without the cost of counting depth.
        match &e.kind {
            Kind::Num(n) => return Ok(Value::Num(*n)),
            Kind::Str(s) => return Ok(Value::Str(s.clone())),
            Kind::Bool(b) => return Ok(Value::Bool(*b)),
            Kind::Null => return Ok(Value::Null),
            Kind::Undefined => return Ok(Value::Undefined),
            Kind::Var(s) => {
                self.line = e.line;
                return self.lookup(scope, *s);
            }
            _ => {}
        }
        self.deeper(|m| m.eval_inner(e, scope))
    }

    fn eval_inner(&mut self, e: &Expr, scope: u32) -> Res<Value> {
        self.line = e.line;
        match &e.kind {
            Kind::Template(texts, values) => self.template(texts, values, scope),
            Kind::Array(items) => {
                let items = self.args(items, scope)?;
                self.array(items)
            }
            Kind::Object(props) => self.make_object(props, scope),
            Kind::Function(f) => {
                let this = if f.arrow { self.find(scope, self.this).map(|v| v.value.clone()) } else { None };
                // A named function can call itself.
                let home = if f.name.is_some() { self.scope(scope)? } else { scope };
                let value = Value::Function(self.alloc(Cell::Function { code: f.clone(), scope: home, this })?);
                if let Some(name) = f.name {
                    self.define(home, name, value.clone(), false)?;
                }
                Ok(value)
            }
            Kind::Unary(op, a) => self.unary(op, a, scope),
            Kind::Binary(op, a, b) => {
                let a = self.eval(a, scope)?;
                let b = self.eval(b, scope)?;
                self.line = e.line;
                self.binary(op, &a, &b)
            }
            Kind::Logic(op, a, b) => {
                let v = self.eval(a, scope)?;
                let keep = match *op {
                    "&&" => !Self::truthy(&v),
                    "||" => Self::truthy(&v),
                    _ => !matches!(v, Value::Undefined | Value::Null),
                };
                if keep { Ok(v) } else { self.eval(b, scope) }
            }
            Kind::Cond(test, yes, no) => {
                let yes = if Self::truthy(&self.eval(test, scope)?) { yes } else { no };
                self.eval(yes, scope)
            }
            Kind::Assign(to, op, value) => self.assign(to, op, value, scope, e.line),
            Kind::Update { target, add, prefix } => {
                let place = self.open(target, scope)?;
                let old = self.read_place(target, &place, scope)?;
                let old = self.num(&old)?;
                self.write_place(target, &place, Value::Num(old + add), scope)?;
                Ok(Value::Num(if *prefix { old + add } else { old }))
            }
            Kind::Member(of, name, maybe) => {
                let of = self.eval(of, scope)?;
                self.line = e.line;
                if self.cut(&of, *maybe) {
                    return Ok(Value::Undefined);
                }
                if let Value::Object(i) = of {
                    return Ok(self.prop(i, name)?.unwrap_or(Value::Undefined));
                }
                self.get(&of, &Value::Str(name.clone()))
            }
            Kind::Index(of, i, maybe) => {
                let of = self.eval(of, scope)?;
                if self.cut(&of, *maybe) {
                    return Ok(Value::Undefined);
                }
                let i = self.eval(i, scope)?;
                self.line = e.line;
                self.get(&of, &i)
            }
            Kind::Chain(inner) => {
                let outer = core::mem::take(&mut self.cut_short);
                let v = self.eval(inner, scope);
                self.cut_short = outer;
                v
            }
            Kind::Call(f, args, maybe) => self.call_expr(f, args, *maybe, scope, e.line),
            Kind::New(what, args) => {
                let args = self.args(args, scope)?;
                self.construct(what, args)
            }
            Kind::Sequence(all) => {
                let mut last = Value::Undefined;
                for e in all.paid(self)? {
                    last = self.eval(e, scope)?;
                }
                Ok(last)
            }
            _ => unreachable!(),
        }
    }

    /// Whether a `?.` chain ends here, or has ended already.
    fn cut(&mut self, of: &Value, maybe: bool) -> bool {
        self.cut_short |= maybe && matches!(of, Value::Undefined | Value::Null);
        self.cut_short
    }

    fn template(&mut self, texts: &Many<Rc<str>>, values: &Many<Expr>, scope: u32) -> Res<Value> {
        let (texts, values) = (texts.paid(self)?, values.paid(self)?);
        let mut out = Text::default();
        out.add(self, &texts[0])?;
        for (v, text) in values.iter().zip(&texts[1..]) {
            let v = self.eval(v, scope)?;
            out.write(self, &v)?;
            out.add(self, text)?;
        }
        Ok(out.done())
    }

    fn make_object(&mut self, props: &Many<Prop>, scope: u32) -> Res<Value> {
        let props = props.paid(self)?;
        let o = self.alloc(Cell::Object(Vec::with_capacity(props.len())))?;
        for p in props {
            match p {
                Prop::Value(k, v) => {
                    let k = self.key(k, scope)?;
                    let v = self.eval(v, scope)?;
                    self.set_prop(o, k, v)?;
                }
                Prop::Spread(e) => match self.eval(e, scope)? {
                    Value::Object(from) => {
                        for (k, v) in self.copy_props(from)? {
                            self.work(1)?;
                            self.set_prop(o, k, v)?;
                        }
                    }
                    Value::Array(from) => {
                        for (i, v) in self.copy_list(from)?.into_iter().enumerate() {
                            self.set_prop(o, format!("{i}").into(), v)?;
                        }
                    }
                    _ => {}
                },
            }
        }
        Ok(Value::Object(o))
    }

    fn unary(&mut self, op: &str, a: &Expr, scope: u32) -> Res<Value> {
        if op == "delete" {
            return match &a.kind {
                Kind::Member(..) | Kind::Index(..) => {
                    let (of, key) = self.place(a, scope)?;
                    let name = self.text(&key)?;
                    match of {
                        Value::Object(i) => self.delete_prop(i, &name)?,
                        Value::Array(i) => {
                            let list = self.list_mut(i)?;
                            if let Some(v) = name.parse::<usize>().ok().and_then(|n| list.get_mut(n)) {
                                *v = Value::Undefined;
                            }
                        }
                        _ => {}
                    }
                    Ok(Value::Bool(true))
                }
                _ => self.throw("delete needs a property"),
            };
        }
        if let ("typeof", Kind::Var(s)) = (op, &a.kind) {
            let n = self.names.list[*s as usize].clone();
            if self.find(scope, *s).is_none() && is_native("", &n).is_none() {
                return Ok(Value::Str("undefined".into()));
            }
        }
        let v = self.eval(a, scope)?;
        Ok(match op {
            "!" => Value::Bool(!Self::truthy(&v)),
            "-" => Value::Num(-self.num(&v)?),
            "+" => Value::Num(self.num(&v)?),
            "~" => Value::Num(!int32(self.num(&v)?) as f64),
            "typeof" => Value::Str(Self::kind(&v).into()),
            _ => Value::Undefined,
        })
    }

    fn binary(&mut self, op: &str, a: &Value, b: &Value) -> Res<Value> {
        if let (Value::Num(x), Value::Num(y)) = (a, b) {
            let (x, y) = (*x, *y);
            match op {
                "+" => return Ok(Value::Num(x + y)),
                "<" => return Ok(Value::Bool(x < y)),
                ">" => return Ok(Value::Bool(x > y)),
                "<=" => return Ok(Value::Bool(x <= y)),
                ">=" => return Ok(Value::Bool(x >= y)),
                _ => {}
            }
        }
        Ok(match op {
            "===" => Value::Bool(self.equal(a, b)?),
            "!==" => Value::Bool(!self.equal(a, b)?),
            "==" => Value::Bool(self.loosely(a, b)?),
            "!=" => Value::Bool(!self.loosely(a, b)?),
            "+" => {
                let simple = |v: &Value| matches!(v, Value::Num(_) | Value::Bool(_) | Value::Null | Value::Undefined);
                if simple(a) && simple(b) {
                    return Ok(Value::Num(self.num(a)? + self.num(b)?));
                }
                let mut out = Text::default();
                out.write(self, a)?;
                out.write(self, b)?;
                out.done()
            }
            "<" | ">" | "<=" | ">=" => {
                self.comparing(a, 1)?;
                let order = match (a, b) {
                    (Value::Str(a), Value::Str(b)) => Some(a.cmp(b)),
                    _ => self.num(a)?.partial_cmp(&self.num(b)?),
                };
                Value::Bool(order.is_some_and(|o| match op {
                    "<" => o.is_lt(),
                    ">" => o.is_gt(),
                    "<=" => o.is_le(),
                    _ => o.is_ge(),
                }))
            }
            "in" => match b {
                Value::Object(i) => {
                    let k = self.text(a)?;
                    Value::Bool(self.prop(*i, &k)?.is_some())
                }
                Value::Array(i) => {
                    let n = self.num(a)?;
                    Value::Bool((n as usize) < self.list(*i).len() && n >= 0.0)
                }
                _ => return self.throw("`in` needs an object"),
            },
            "instanceof" => Value::Bool(matches!(
                (a, b),
                (Value::Array(_), Value::Native("Array")) | (Value::Date(_), Value::Native("Date"))
            )),
            _ => {
                let (x, y) = (self.num(a)?, self.num(b)?);
                let (i, j) = (int32(x), int32(y));
                Value::Num(match op {
                    "-" => x - y,
                    "*" => x * y,
                    "/" => x / y,
                    "%" => libm::fmod(x, y),
                    "**" => libm::pow(x, y),
                    "&" => (i & j) as f64,
                    "|" => (i | j) as f64,
                    "^" => (i ^ j) as f64,
                    "<<" => i.wrapping_shl(j as u32) as f64,
                    ">>" => i.wrapping_shr(j as u32) as f64,
                    ">>>" => (i as u32).wrapping_shr(j as u32) as f64,
                    _ => unreachable!(),
                })
            }
        })
    }

    /// Evaluate the parts of a place once, however often it's then used.
    fn open(&mut self, to: &Pattern, scope: u32) -> Res<Option<(Value, Value)>> {
        if let Pattern::Place(e) = to { self.place(e, scope).map(Some) } else { Ok(None) }
    }
    fn read_place(&mut self, to: &Pattern, place: &Option<(Value, Value)>, scope: u32) -> Res<Value> {
        match (to, place) {
            (Pattern::Name(s), _) => self.lookup(scope, *s),
            (_, Some((of, key))) => self.get(of, key),
            _ => self.throw("this can't be assigned to"),
        }
    }
    fn write_place(&mut self, to: &Pattern, place: &Option<(Value, Value)>, v: Value, scope: u32) -> Res<()> {
        match (to, place) {
            (_, Some((of, key))) => self.set(of, key, v),
            _ => self.bind(to, v, scope, None),
        }
    }

    fn assign(&mut self, to: &Pattern, op: &str, value: &Expr, scope: u32, line: u32) -> Res<Value> {
        let place = self.open(to, scope)?;
        let v = match op {
            "" => self.eval(value, scope)?,
            "&&" | "||" | "??" => {
                let old = self.read_place(to, &place, scope)?;
                let keep = match op {
                    "&&" => !Self::truthy(&old),
                    "||" => Self::truthy(&old),
                    _ => !matches!(old, Value::Undefined | Value::Null),
                };
                if keep {
                    return Ok(old);
                }
                self.eval(value, scope)?
            }
            _ => {
                let old = self.read_place(to, &place, scope)?;
                let v = self.eval(value, scope)?;
                self.line = line;
                self.binary(op, &old, &v)?
            }
        };
        self.line = line;
        self.write_place(to, &place, v.clone(), scope)?;
        Ok(v)
    }

    fn args(&mut self, args: &Many<Arg>, scope: u32) -> Res<Vec<Value>> {
        let args = args.paid(self)?;
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            let v = self.eval(&a.value, scope)?;
            if a.spread {
                out.extend(self.items(&v)?);
            } else {
                out.push(v);
            }
        }
        Ok(out)
    }

    fn call_expr(&mut self, f: &Expr, args: &Many<Arg>, maybe: bool, scope: u32, line: u32) -> Res<Value> {
        // `of.name(…)`: either a function kept in an object, or a built-in one.
        let (of, name) = match &f.kind {
            Kind::Member(of, name, maybe) => {
                let of = self.eval(of, scope)?;
                if self.cut(&of, *maybe) {
                    return Ok(Value::Undefined);
                }
                (of, name.clone())
            }
            Kind::Index(of, i, false) => {
                let of = self.eval(of, scope)?;
                let i = self.eval(i, scope)?;
                let f = self.get(&of, &i)?;
                let args = self.args(args, scope)?;
                self.line = line;
                return self.call(&f, args, Some(of));
            }
            _ => {
                let f = self.eval(f, scope)?;
                if self.cut(&f, maybe) {
                    return Ok(Value::Undefined);
                }
                let args = self.args(args, scope)?;
                self.line = line;
                return self.call(&f, args, None);
            }
        };
        let own = match &of {
            Value::Object(i) => self.prop(*i, &name)?,
            Value::Native(_) => Some(self.get(&of, &Value::Str(name.clone()))?),
            _ => None,
        };
        if maybe && matches!(own, Some(Value::Undefined | Value::Null)) || maybe && own.is_none() && matches!(of, Value::Object(_)) {
            self.cut_short = true;
            return Ok(Value::Undefined);
        }
        let args = self.args(args, scope)?;
        self.line = line;
        match own {
            Some(f @ (Value::Function(_) | Value::Native(_))) => self.call(&f, args, Some(of)),
            Some(_) => self.throw(&format!("{name} isn't a function")),
            None => self.method(&of, &name, args),
        }
    }

    pub fn call(&mut self, f: &Value, mut args: Vec<Value>, this: Option<Value>) -> Res<Value> {
        let (code, scope, bound) = match f {
            Value::Native(name) => return self.native(name, args),
            Value::Function(i) => match &self.cells[*i as usize] {
                Cell::Function { code, scope, this } => (code.clone(), *scope, this.clone()),
                _ => unreachable!(),
            },
            _ => return self.throw("this isn't a function"),
        };
        self.work(1)?;
        let line = self.line;
        let scope = self.scope(scope)?;
        if let Some(this) = if code.arrow { bound } else { this } {
            self.define(scope, self.this, this, false)?;
        }
        let params = code.params.paid(self)?;
        if let Some(rest) = &code.rest {
            let left = args.split_off(params.len().min(args.len()));
            let left = self.array(left)?;
            self.bind(rest, left, scope, Some(false))?;
        }
        let mut args = args.into_iter();
        for p in params {
            self.bind_slot(p, args.next().unwrap_or(Value::Undefined), scope, Some(false))?;
        }
        let outer = core::mem::take(&mut self.cut_short);
        let out = self.deeper(|m| m.body(&code.body, scope));
        self.cut_short = outer;
        let out = out?;
        self.line = line;
        Ok(if let Flow::Return(v) = out { v } else { Value::Undefined })
    }
}

fn letter(c: char) -> Value {
    let mut buffer = [0; 4];
    Value::Str((&*c.encode_utf8(&mut buffer)).into())
}
