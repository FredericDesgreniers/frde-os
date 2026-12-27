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

/// What each app can be asked to do.
pub fn actions(state: &State) -> Value {
    let host = Live(state, state.now);
    let mut out = serde_json::Map::new();
    for (name, v) in state.views.iter().filter(|(_, v)| v.error.is_none() && v.code.contains("actions")) {
        let known = Program::new(&v.code, v.born, &host).map_or(Vec::new(), |p| p.actions);
        if !known.is_empty() {
            let known = known.into_iter().map(|(action, about)| (action, Value::from(about)));
            out.insert(name.clone(), Value::Object(known.collect()));
        }
    }
    Value::Object(out)
}

/// Changes in words, for whoever caused them.
pub fn explain(changes: &[Change]) -> String {
    if changes.is_empty() {
        return "Nothing changed.".into();
    }
    let path = |c: &Change| c.at.iter().map(|s| s.as_str().map_or(s.to_string(), String::from)).collect::<Vec<_>>().join(".");
    let mut out = String::from("Now ");
    for (i, c) in changes.iter().enumerate() {
        if i == 12 || out.len() > 1500 {
            out += &format!(" and {} more", changes.len() - i);
            break;
        }
        if i > 0 {
            out += ", ";
        }
        let to = if c.gone { "removed".to_string() } else { c.to.to_string() };
        out += &format!("{} = {}", path(c), to.chars().take(300).collect::<String>());
    }
    out + "."
}
