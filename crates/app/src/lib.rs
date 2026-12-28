//! Interactive apps. An app is code in a small language, a subset of
//! JavaScript, that a view runs on the machine itself: no model is involved
//! while someone uses it.
//!
//! An app is made of a few well-known names. It needs `view`, or `actions` or
//! `event` to be of use without a screen:
//!
//! - `state`: plain data that outlives changes to the code
//! - `view()`: the components to show
//! - `tick()`: runs every `every` milliseconds
//! - `key(name)`: a key was pressed
//! - `event(e)`: something happened in the system, or a web answer came
//! - `actions`: what others may ask of it, each with `about` and `run(with)`
//!
//! An app holds nothing itself. [`Program::run`] takes its variables and one
//! [`Input`], and returns the new variables and the commands it gave, so an
//! app's state is a reduction of its inputs. Whoever calls it keeps both.
//!
//! Owns: the language, its limits, and what one run of an app changes.
//! Never: keeps the system's copy of an app's variables, or carries out its commands. `App` keeps them only to try one out.
//! Instead: both go in `harness`; components go in `ui`.
//! Distrusts: the code of every app, and the values it's given.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod keep;
mod lib_calls;
mod parse;
mod run;

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::cell::RefCell;
use fos_ui::{At, Node};
pub use keep::{apply, diff, fits, Change};
pub use run::Host;
use run::{Error, Machine, Res, Value};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

/// The action of a button that calls a function of its app.
pub const CALL: &str = "app.call";
pub const MAX_CODE: usize = 64 * 1024;
/// Most an app's variables may take, as JSON.
pub const MAX_DATA: usize = 128 * 1024;
/// Steps one call may take. At most about 50 ms on a slow machine.
const STEPS: u64 = 1_000_000;
/// Steps for trying an app out before it's saved.
const TRIAL_STEPS: u64 = 6_000_000;

/// The one way anything reaches an app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Input {
    Tick,
    Key(String),
    Event(Json),
    Press(Press),
    /// Someone asks for one of its `actions`.
    Run { action: String, with: Json },
}

/// A button by its label, its number, or both. A canvas by the place on it, and a map by the latitude and longitude.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Press {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(i32, i32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<(f64, f64)>,
    /// What was typed into the inputs.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub form: Map<String, Json>,
}

impl Input {
    pub fn describe(&self) -> String {
        match self {
            Input::Tick => "tick".into(),
            Input::Key(k) => format!("key {}", if k == " " { "Space" } else { k }),
            Input::Event(e) => format!("heard {}", e["type"].as_str().unwrap_or("something")),
            Input::Press(p) => match (&p.button, p.at) {
                (Some(b), _) if !b.is_empty() => format!("pressed {b}"),
                (_, Some((x, y))) => format!("pressed at {x}, {y}"),
                _ if p.place.is_some() => p.place.map_or(String::new(), |(lat, lon)| format!("pressed the map at {lat}, {lon}")),
                _ => "pressed a button".into(),
            },
            Input::Run { action, .. } => format!("asked to {action}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// The input doesn't fit what is on screen. The app is fine.
    Refused(String),
    /// The app's code failed. Its variables are as they were.
    Broke(String),
}

/// What an input made the app do.
#[derive(Debug, Default)]
pub struct Did {
    /// The new variables, if any changed.
    pub vars: Option<Json>,
    pub commands: Vec<Json>,
    /// What the function returned, for whoever asked. Only for actions and events.
    pub answer: Option<Json>,
    /// Milliseconds until the next tick, if the app has any.
    pub every: Option<u64>,
    /// Steps it took.
    pub cost: u64,
}

/// An app's code, ready to run on any state of it.
pub struct Program {
    names: parse::Names,
    code: Vec<parse::Stmt>,
    constants: Map<String, Json>,
    /// The code runs from the top around every input. Giving it the same
    /// random numbers and time makes that come out the same.
    born: u64,
    pub ticks: bool,
    pub keys: bool,
    pub hears: bool,
    /// What others can ask of it, and what each is about.
    pub actions: Vec<(String, String)>,
    /// Whether every mistake in what it shows counts, as when it's tried out.
    strict: bool,
}

/// The host while the code runs from the top.
struct AtBirth<'a>(&'a dyn Host, u64);
impl Host for AtBirth<'_> {
    fn now(&self) -> u64 {
        self.1
    }
    fn read(&self, path: &str) -> Option<String> {
        self.0.read(path)
    }
    fn files(&self) -> Vec<String> {
        self.0.files()
    }
}

impl Program {
    pub fn new(code: &str, born: u64, host: &dyn Host) -> Result<Program, String> {
        if code.len() > MAX_CODE {
            return Err("an app can have at most 64 KiB of code".into());
        }
        let mut names = parse::Names::default();
        let code = parse::parse(code, &mut names).map_err(|(line, why)| format!("line {line}: {why}"))?;
        let mut p = Program { names, code, constants: Map::new(), born, ticks: false, keys: false, hears: false, strict: false, actions: vec![] };
        let birth = AtBirth(host, born);
        let (mut m, initial) = p.top(&birth)?;
        let mut has = |name: &str| matches!(m.global(name), Some(Value::Function(_)));
        let shows = has("view");
        (p.ticks, p.keys, p.hears) = (has("tick"), has("key"), has("event"));
        p.actions = actions(&mut m)?;
        if !shows && !p.hears && p.actions.is_empty() {
            return Err("the app needs a function view() that returns components, or else actions or a function event()".into());
        }
        let constants = m.save(&initial, None).map_err(|e| explain(&mut m, e))?;
        if let Json::Object(c) = constants {
            p.constants = c;
        }
        Ok(p)
    }

    /// Run the code from the top.
    fn top<'h>(&self, host: &'h dyn Host) -> Result<(Machine<'h>, Vec<Value>), String> {
        let mut m = Machine::new(self.names.clone(), host, self.born);
        m.refill(STEPS);
        m.program(&self.code).map_err(|e| explain(&mut m, e))?;
        let initial = m.globals().into_iter().map(|(_, v, _)| v).collect();
        Ok((m, initial))
    }

    /// The app as it is between two inputs.
    fn wake<'h>(&self, vars: &Json, host: &'h dyn Host, birth: &'h AtBirth<'h>) -> Result<(Machine<'h>, Vec<Value>), String> {
        let (mut m, initial) = self.top(birth)?;
        m.refill(STEPS);
        m.load(vars, &initial).map_err(|e| explain(&mut m, e))?;
        m.settle();
        m.host = host;
        m.refill(STEPS);
        // Every input gets its own random numbers.
        m.random = host.now().wrapping_mul(0x2545_F491_4F6C_DD1D) ^ self.born ^ (vars.to_string().len() as u64) << 40;
        Ok((m, initial))
    }

    /// The variables a new app starts with, and the commands it gives at once.
    /// Values in `state` replace those the code starts with, if they are of the
    /// same kind.
    pub fn begin(&self, state: &Json, host: &dyn Host) -> Result<(Json, Did), String> {
        let birth = AtBirth(host, self.born);
        let (mut m, initial) = self.top(&birth)?;
        let commands = core::mem::take(&mut m.commands);
        m.refill(STEPS);
        let vars = m.carry(state).and_then(|_| m.save(&initial, Some(&self.constants))).map_err(|e| explain(&mut m, e))?;
        fitting(&vars)?;
        let every = self.every_in(&mut m);
        Ok((vars, Did { commands, every, ..Default::default() }))
    }

    fn every_in(&self, m: &mut Machine) -> Option<u64> {
        self.ticks.then(|| match m.global("every") {
            Some(Value::Num(n)) if n.is_finite() => n.clamp(16.0, 86_400_000.0) as u64,
            _ => 1000,
        })
    }

    /// Milliseconds between ticks, if the app has any.
    pub fn every(&self, vars: &Json, host: &dyn Host) -> Option<u64> {
        if !self.ticks {
            return None;
        }
        let birth = AtBirth(host, self.born);
        self.wake(vars, host, &birth).ok().and_then(|(mut m, _)| self.every_in(&mut m))
    }

    /// Reduce: one input on top of `vars`.
    pub fn run(&self, vars: &Json, input: &Input, host: &dyn Host) -> Result<Did, Fault> {
        let birth = AtBirth(host, self.born);
        let (mut m, initial) = self.wake(vars, host, &birth).map_err(Fault::Broke)?;
        let (place, f, args) = match input {
            Input::Tick => ("tick()", m.global("tick"), vec![]),
            Input::Key(k) => ("key()", m.global("key"), vec![json!(k)]),
            Input::Event(e) => ("event()", m.global("event"), vec![e.clone()]),
            Input::Run { action, with } => {
                if !self.actions.iter().any(|(name, _)| name == action) {
                    let all: Vec<&str> = self.actions.iter().map(|(name, _)| name.as_str()).collect();
                    return Err(Fault::Refused(format!("it has no action {action}, only: {}", all.join(", "))));
                }
                ("an action", run_of(&mut m, action), vec![with.clone()])
            }
            Input::Press(p) => {
                let mut actions = vec![];
                let tree = show(&mut m, &mut actions, self.strict).map_err(Fault::Broke)?;
                m.looked();
                m.refill(STEPS);
                let (action, arg) = find(&tree, p).map_err(Fault::Refused)?;
                if action["do"] != CALL {
                    // A button may also hold a command as plain data.
                    let fields = p.form.iter().map(|(k, v)| (k.clone(), v.as_str().map_or(v.to_string(), String::from))).collect();
                    let commands = vec![fos_ui::fill_action(&action, &fields)];
                    return Ok(Did { vars: None, commands, answer: None, every: self.every_in(&mut m), cost: m.spent });
                }
                let n = action["n"].as_u64().unwrap_or(0) as usize;
                ("a button's action", actions.get(n).cloned(), arg)
            }
        };
        // Who asks with the wrong things gets an error. That's no reason to stop the app.
        let asked = matches!(input, Input::Run { .. });
        let broke = |m: &mut Machine, e| {
            let why = format!("in {place}: {}", explain(m, e));
            if asked { Fault::Refused(why) } else { Fault::Broke(why) }
        };
        let mut answer = None;
        if let Some(f @ Value::Function(_)) = f {
            let done = args.iter().map(|a| m.value_of(a)).collect::<Res<_>>().and_then(|args| m.call(&f, args, None));
            let returned = done.map_err(|e| broke(&mut m, e))?;
            if (asked || matches!(input, Input::Event(_))) && !matches!(returned, Value::Undefined | Value::Null) {
                match m.json_of(&returned, 0, None) {
                    Ok(v) => answer = Some(v),
                    Err(e) if asked => return Err(broke(&mut m, e)),
                    // Most events are nobody's question, so what comes back may be anything.
                    Err(_) => {}
                }
            }
        }
        let commands = core::mem::take(&mut m.commands);
        let mut new = None;
        if m.changed() {
            m.refill(STEPS);
            let now = m.save(&initial, Some(&self.constants)).map_err(|e| broke(&mut m, e))?;
            fitting(&now).map_err(Fault::Broke)?;
            new = Some(now);
        }
        m.refill(STEPS);
        Ok(Did { vars: new, commands, answer, every: self.every_in(&mut m), cost: m.spent })
    }

    /// The components to show for `vars`. Changes nothing.
    pub fn view(&self, vars: &Json, host: &dyn Host) -> Result<Node, String> {
        let birth = AtBirth(host, self.born);
        let (mut m, _) = self.wake(vars, host, &birth)?;
        show(&mut m, &mut vec![], self.strict)
    }
}

/// The function of an action.
fn run_of(m: &mut Machine, name: &str) -> Option<Value> {
    let Some(Value::Object(all)) = m.global("actions") else { return None };
    let Some(Value::Object(one)) = m.prop(all, name) else { return None };
    m.prop(one, "run").filter(|f| matches!(f, Value::Function(_)))
}

/// The actions of an app. A variable that only happens to have that name has no functions in it.
fn actions(m: &mut Machine) -> Result<Vec<(String, String)>, String> {
    let Some(Value::Object(all)) = m.global("actions") else { return Ok(vec![]) };
    let names: Vec<String> = m.props(all).iter().map(|(name, _)| name.to_string()).collect();
    let runs: Vec<bool> = names.iter().map(|n| run_of(m, n).is_some()).collect();
    if !runs.contains(&true) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for (name, runs) in names.into_iter().zip(runs) {
        let about = match m.prop(all, &name) {
            Some(Value::Object(one)) => m.prop(one, "about"),
            _ => None,
        };
        match about {
            Some(Value::Str(about)) if runs => out.push((name, about.to_string())),
            _ => return Err(format!("the action {name} needs a text `about` that says what it does and takes, and a function `run`")),
        }
    }
    Ok(out)
}

fn fitting(vars: &Json) -> Result<(), String> {
    if vars.to_string().len() > MAX_DATA {
        return Err("the app's variables hold more than 128 KiB".into());
    }
    Ok(())
}

fn show(m: &mut Machine, actions: &mut Vec<Value>, strict: bool) -> Result<Node, String> {
    m.looking = true;
    let shown = match m.global("view") {
        Some(f) => m.call(&f, vec![], None).and_then(|v| m.json_of(&v, 0, Some(actions))),
        None => return Ok(without_a_screen(m)),
    };
    let tree = shown.map_err(|e| format!("in view(): {}", explain(m, e)))?;
    m.commands.clear();
    let tree = match tidy(tree, false) {
        Some(Json::Array(children)) => json!({"type": "column", "children": children}),
        Some(v) => v,
        None => return Err("view() returned nothing".into()),
    };
    let read = |tree: &Json| {
        let node = Node::deserialize(tree).map_err(|e| e.to_string())?;
        node.validate(&mut |_| Ok(())).map_err(|e| e.0)?;
        Ok(node)
    };
    // One that is being tried out hears of every mistake. One that is in use may be
    // from before some of them were mistakes.
    let node = match read(&tree) {
        Err(why) if !strict => read(&Node::as_before(&tree)).map_err(|_: String| why),
        node => node,
    };
    node.map_err(|e| format!("view() returned a component that isn't right: {e}"))
}

/// What there is to see of an app that has no view().
fn without_a_screen(m: &mut Machine) -> Node {
    let mut items = vec![];
    for (name, about) in actions(m).unwrap_or_default() {
        items.push(json!({"title": name, "detail": about}));
    }
    let text = json!({"type": "text", "text": "This works in the background and has no screen of its own.", "tone": "muted"});
    let tree = json!({"type": "column", "children": [text, {"type": "list", "items": items}]});
    serde_json::from_value(tree).unwrap_or(Node::Divider)
}

/// The labels of everything that can be pressed, with a number for each function.
pub fn buttons(tree: &Node) -> Vec<(String, Json)> {
    let mut out = vec![];
    tree.walk(&mut |n| {
        if let Some((label, action)) = n.press() {
            out.push((label, action.clone()));
        }
        if let Node::Map(m) = n {
            out.extend(m.presses().map(|(label, action)| (label.clone(), action.clone())));
        }
    });
    out
}

/// The action that `press` means, and what to call it with.
fn find(tree: &Node, press: &Press) -> Result<(Json, Vec<Json>), String> {
    if let Some((x, y)) = press.at {
        let mut found = None;
        tree.walk(&mut |n| {
            if let Node::Canvas { action, .. } = n {
                let wanted = !action.is_null() && press.n.is_none_or(|n| action["n"] == n);
                if found.is_none() && wanted {
                    found = Some(action.clone());
                }
            }
        });
        return Ok((found.ok_or("there's no canvas to press there")?, vec![json!(x), json!(y)]));
    }
    if let Some((lat, lon)) = press.place {
        let mut found = None;
        tree.walk(&mut |n| match n {
            Node::Map(m) if found.is_none() && !m.action.is_null() && press.n.is_none_or(|n| m.action["n"] == n) => found = Some(m.action.clone()),
            _ => {}
        });
        return Ok((found.ok_or("there's no map to press there")?, vec![json!(lat), json!(lon)]));
    }
    let all = buttons(tree);
    let numbered = |(label, action): &&(String, Json)| {
        press.n.is_some_and(|n| action["n"] == n) && press.button.as_ref().is_none_or(|b| b == label)
    };
    let by_name = |b: &str| {
        all.iter().find(|(label, _)| label == b).or_else(|| all.iter().find(|(label, _)| label.eq_ignore_ascii_case(b)))
    };
    let found = all.iter().find(numbered).or_else(|| press.button.as_deref().and_then(by_name));
    let Some((_, action)) = found else {
        let labels: Vec<&str> = all.iter().map(|(l, _)| l.as_str()).take(40).collect();
        return Err(format!("there's no such button now, only: {}", labels.join(", ")));
    };
    let mut form = Map::new();
    tree.walk(&mut |n| {
        if let Node::Input { name, value, .. } = n {
            form.insert(name.clone(), json!(value));
        }
    });
    form.extend(press.form.clone());
    Ok((action.clone(), vec![Json::Object(form)]))
}

/// An app with its variables, for trying one out away from the system.
pub struct App {
    pub program: Program,
    pub vars: Json,
}

impl App {
    /// `saved` is an earlier `state` to continue from.
    pub fn start(code: &str, saved: &Json, host: &dyn Host) -> Result<(App, Did), String> {
        let program = Program::new(code, host.now(), host)?;
        let (vars, did) = program.begin(saved, host)?;
        Ok((App { program, vars }, did))
    }

    pub fn input(&mut self, host: &dyn Host, input: Input) -> Result<Did, String> {
        match self.program.run(&self.vars, &input, host) {
            Ok(did) => {
                if let Some(v) = &did.vars {
                    self.vars = v.clone();
                }
                Ok(did)
            }
            Err(Fault::Refused(why) | Fault::Broke(why)) => Err(why),
        }
    }
    pub fn tick(&mut self, host: &dyn Host) -> Result<Did, String> {
        self.input(host, Input::Tick)
    }
    pub fn key(&mut self, host: &dyn Host, key: &str) -> Result<Did, String> {
        self.input(host, Input::Key(key.into()))
    }
    pub fn event(&mut self, host: &dyn Host, event: &Json) -> Result<Did, String> {
        self.input(host, Input::Event(event.clone()))
    }
    pub fn view(&self, host: &dyn Host) -> Result<Node, String> {
        self.program.view(&self.vars, host)
    }
}

/// Whether a saved value can stand in for the one the code starts with.
fn compatible(old: &Value, new: &Value) -> bool {
    matches!(old, Value::Null | Value::Undefined)
        || matches!(new, Value::Null)
        || matches!((old, new), (Value::Array(_), Value::Array(_)))
        || Machine::kind(old) == Machine::kind(new) && matches!(old, Value::Array(_)) == matches!(new, Value::Array(_))
}

fn explain(m: &mut Machine, e: Error) -> String {
    match e {
        Error::Stop(why, line) => format!("line {line}: {why}"),
        Error::Thrown(v, line) => {
            // Describing it needs a few steps of its own.
            m.refill(10_000);
            let message = if let Value::Object(i) = v { m.prop(i, "message") } else { None };
            let text = m.text(&message.unwrap_or(v)).map_or("an error".to_string(), |t| t.chars().take(300).collect());
            format!("line {line}: {text}")
        }
    }
}

/// Accept what people write in JavaScript: numbers as text, `cond && x` as a
/// child, a bare text among components, and fractions for pixels.
fn tidy(v: Json, pixels: bool) -> Option<Json> {
    match v {
        Json::Null | Json::Bool(false) => None,
        Json::Array(a) => {
            let mut out = vec![];
            for v in a {
                match v {
                    // Lists of components may be nested, as from `map`.
                    Json::Array(inner) if !pixels => {
                        if let Some(Json::Array(inner)) = tidy(Json::Array(inner), false) {
                            out.extend(inner);
                        }
                    }
                    // What is left of `message && component`.
                    Json::String(s) if !pixels && s.is_empty() => {}
                    Json::String(s) if !pixels => out.push(json!({"type": "text", "text": s})),
                    Json::Number(n) if !pixels => out.push(json!({"type": "text", "text": n.to_string()})),
                    v => out.extend(tidy(v, pixels)),
                }
            }
            Some(Json::Array(out))
        }
        Json::Object(mut o) => {
            let kind = o.get("type").and_then(Json::as_str).unwrap_or("").to_string();
            for (k, v) in o.iter_mut() {
                let old = core::mem::take(v);
                *v = match (k.as_str(), old) {
                    ("action", v) => v,
                    ("center" | "zoom" | "markers" | "shapes", v) if kind == "map" => exactly(v).unwrap_or(Json::Null),
                    ("text" | "label" | "title" | "detail" | "badge" | "placeholder" | "name", Json::Number(n)) => Json::String(n.to_string()),
                    ("text" | "label" | "title" | "detail" | "badge" | "placeholder", Json::Null) => Json::String(String::new()),
                    ("value", Json::Number(n)) if kind == "stat" || kind == "input" => Json::String(n.to_string()),
                    ("value", Json::Number(n)) => whole(&n),
                    ("primary" | "mono" | "bold" | "strike" | "stretch" | "smooth" | "center", v) => Json::Bool(!matches!(v, Json::Null | Json::Bool(false))),
                    (_, Json::Number(n)) => whole(&n),
                    // What is left of `chosen && "accent"`.
                    (_, Json::Bool(false)) => Json::Null,
                    // A list of components, and not of numbers or parts of a text.
                    ("children" | "items" | "points", v @ Json::Array(_)) => tidy(v, false).unwrap_or(Json::Null),
                    ("shapes", v) => {
                        let mut out = vec![];
                        shapes(v, &mut out);
                        Json::Array(out)
                    }
                    (_, v @ (Json::Array(_) | Json::Object(_))) => tidy(v, true).unwrap_or(Json::Null),
                    (_, v) => v,
                };
            }
            o.retain(|_, v| !v.is_null());
            Some(Json::Object(o))
        }
        // Only what is measured in pixels: `"50%"` stays a text.
        Json::Number(n) if pixels => Some(whole(&n)),
        v => Some(v),
    }
}

/// A canvas's shapes, from lists that may hold lists.
fn shapes(v: Json, out: &mut Vec<Json>) {
    match v {
        Json::Array(a) => a.into_iter().for_each(|v| shapes(v, out)),
        // What is left of `count && shape`.
        Json::Number(_) | Json::Bool(_) => {}
        v => out.extend(tidy(v, true)),
    }
}

/// What is on a map, where half a degree is far. Only what is left of a condition goes.
fn exactly(v: Json) -> Option<Json> {
    match v {
        Json::Null | Json::Bool(false) => None,
        Json::Array(a) => {
            let mut out = vec![];
            for v in a {
                match v {
                    // Lists of what is on it may be nested, as from `map`. A place is a list too.
                    Json::Array(inner) if inner.iter().any(Json::is_object) => {
                        if let Some(Json::Array(inner)) = exactly(Json::Array(inner)) {
                            out.extend(inner);
                        }
                    }
                    v => out.extend(exactly(v)),
                }
            }
            Some(Json::Array(out))
        }
        Json::Object(o) => {
            let part = |(k, v): (String, Json)| match (k.as_str(), v) {
                ("action", v) => (!v.is_null()).then_some((k, v)),
                ("label", Json::Number(n)) => Some((k, Json::String(n.to_string()))),
                (_, v) => exactly(v).map(|v| (k, v)),
            };
            Some(Json::Object(o.into_iter().filter_map(part).collect()))
        }
        v => Some(v),
    }
}

fn whole(n: &serde_json::Number) -> Json {
    let n = n.as_f64().unwrap_or(0.0);
    Json::from(libm::round(n.clamp(-1e15, 1e15)) as i64)
}

/// Try an app out before anyone sees it: start it, let time pass, press every
/// key and button once. Its commands are checked but not carried out.
pub fn try_out(code: &str, saved: &Json, host: &dyn Host, valid: &dyn Fn(&Json) -> Result<(), String>) -> Result<(), String> {
    let mut cost = 0;
    // False when it has been tried enough.
    let tags = RefCell::new(Vec::<Json>::new());
    let mut check = |did: Did, app: &App| -> Result<bool, String> {
        for c in &did.commands {
            let mut tags = tags.borrow_mut();
            if c["tag"].is_string() && !tags.contains(&c["tag"]) && tags.len() < 20 {
                tags.push(c["tag"].clone());
            }
            valid(c).map_err(|e| format!("os() was given a command that isn't right: {e}"))?;
        }
        let node = app.view(host)?;
        node.validate(&mut |a| if a["do"] == CALL { Ok(()) } else { valid(a) }).map_err(|e| e.0)?;
        cost += did.cost;
        Ok(cost < TRIAL_STEPS)
    };
    let (mut app, did) = App::start(code, saved, host)?;
    app.program.strict = true;
    check(did, &app)?;
    let first = app.view(host)?;
    first.slip().map_err(|e| e.0)?;
    let begun = app.vars.clone();
    for round in 0..3 {
        for _ in 0..if app.program.ticks { 20 } else { 0 } {
            let did = app.tick(host)?;
            if !check(did, &app)? {
                return Ok(());
            }
        }
        if app.program.keys && round < 2 {
            for k in ["ArrowUp", "ArrowRight", "ArrowDown", "ArrowLeft", " ", "Enter", "w", "a"] {
                let did = app.key(host, k)?;
                if !check(did, &app)? {
                    return Ok(());
                }
            }
        }
        // Buttons may only make sense on the screen they are on, so start from there.
        if round == 0 {
            let mut presses = vec![];
            first.actions(&mut |a, form, at| {
                if a["do"] == CALL {
                    let form = form.as_object().cloned().unwrap_or_default();
                    let mut press = Press { n: Some(a["n"].as_u64().unwrap_or(0) as usize), form, ..Default::default() };
                    match at {
                        Some(At::Canvas(x, y)) => press.at = Some((x, y)),
                        Some(At::Map(lat, lon)) => press.place = Some((lat, lon)),
                        None => {}
                    }
                    presses.push(press);
                }
            });
            let later = core::mem::replace(&mut app.vars, begun.clone());
            for p in presses.into_iter().take(24) {
                app.vars = begun.clone();
                let did = app.input(host, Input::Press(p))?;
                if !check(did, &app)? {
                    return Ok(());
                }
            }
            app.vars = later;
        }
    }
    let mut news = vec![json!({"type": "timer", "label": "Tea"}), json!({"type": "file", "path": "notes.md"})];
    // Everything it asked of the web fails, in the ways that it will sooner or later.
    for tag in tags.take() {
        news.push(json!({"type": "web", "tag": tag, "status": 0, "body": "", "error": "there's no network"}));
        news.push(json!({"type": "web", "tag": tag, "status": 503, "body": "<h1>Try again later</h1>"}));
    }
    for e in news {
        let did = app.event(host, &e)?;
        check(did, &app)?;
    }
    Ok(())
}
