//! Apps as an agent sees them.
use crate::state::{Live, State};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_app::{buttons, Change, Program};
use serde_json::{json, Value};

/// A view in full: its tree, or an app's code, variables and buttons.
/// Variables beyond `most` bytes in total are left out by size.
pub fn describe(state: &State, name: &str, now: u64, most: usize) -> Value {
    let Some(v) = state.views.get(name) else { return Value::Null };
    if !v.is_app() {
        return json!({"tree": v.tree});
    }
    let mut vars = v.vars.clone();
    if v.vars.to_string().len() > most {
        for v in vars.as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
            let size = v.to_string().len();
            if size > 1000 {
                *v = format!("({size} bytes, view.read shows them)").into();
            }
        }
    }
    let mut out = json!({"code": v.code, "variables": vars});
    let host = Live(state, now);
    match Program::new(&v.code, v.born, &host).and_then(|p| p.view(&v.vars, &host)) {
        Ok(tree) => out["buttons"] = buttons(&tree).into_iter().map(|(label, _)| label).take(60).collect(),
        Err(e) => out["error"] = e.into(),
    }
    if let Some(e) = &v.error {
        out["error"] = e.as_str().into();
    }
    out
}

/// Changes in words, given the variables before them.
pub fn explain(changes: &[Change], before: &Value) -> String {
    if changes.is_empty() {
        return "Nothing changed.".into();
    }
    let mut after = before.clone();
    fos_app::apply(&mut after, changes);
    let short = |v: &Value| v.to_string().chars().take(300).collect::<String>();
    let mut said: Vec<String> = Vec::new();
    // When something leaves a list, the rest moves up, and place by place it
    // would look as if the last one had gone.
    let shorter = |c: &&Change| c.gone && c.at.last().is_some_and(Value::is_number);
    let lists: Vec<&[Value]> = changes.iter().filter(shorter).map(|c| &c.at[..c.at.len() - 1]).collect();
    for at in &lists {
        let (old, new) = (place(before, at), place(&after, at));
        let (gone, added) = (missing(old, new), missing(new, old));
        said.push(format!("{} lost {}", path(at), short(&gone.into())));
        if !added.is_empty() {
            said.push(format!("{} got {}", path(at), short(&added.into())));
        }
    }
    for c in changes.iter().filter(|c| !lists.iter().any(|at| c.at.starts_with(at))) {
        let was = place(before, &c.at);
        let to = if c.gone { "removed".to_string() } else { short(&c.to) };
        let was = if was.is_null() { String::new() } else { format!(" (was {})", short(was)) };
        said.push(format!("{} = {to}{was}", path(&c.at)));
    }
    let mut out = String::from("Now ");
    for (i, s) in said.iter().enumerate() {
        if i == 12 || out.len() > 1500 {
            out += &format!(" and {} more", said.len() - i);
            break;
        }
        if i > 0 {
            out += ", ";
        }
        out += s;
    }
    out + "."
}

fn path(at: &[Value]) -> String {
    at.iter().map(|s| s.as_str().map_or(s.to_string(), String::from)).collect::<Vec<_>>().join(".")
}

fn place<'a>(vars: &'a Value, at: &[Value]) -> &'a Value {
    at.iter().fold(vars, |v, step| match step {
        Value::String(k) => &v[k.as_str()],
        n => &v[n.as_u64().unwrap_or(u64::MAX) as usize],
    })
}

/// What one list has and the other doesn't.
fn missing(from: &Value, other: &Value) -> Vec<Value> {
    let mut other: Vec<&Value> = other.as_array().into_iter().flatten().collect();
    let mut out = Vec::new();
    for v in from.as_array().into_iter().flatten() {
        match other.iter().position(|o| *o == v) {
            Some(i) => drop(other.swap_remove(i)),
            None => out.push(v.clone()),
        }
    }
    out
}
