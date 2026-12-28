//! Apps as an agent sees them.
use crate::{state::{cut, Live, State, View}, types::Look};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_app::{buttons, Program};
use fos_ui::Node;
use fos_json::{json, Value};

/// A view in full: its tree, or an app's code, variables and buttons.
/// Variables beyond `most` bytes in total are left out by size, and code beyond twice that is cut.
pub fn describe(state: &State, name: &str, now: u64, most: usize) -> Value {
    let Some(v) = state.views.get(name) else { return Value::Null };
    if !v.is_app() {
        let mut out = json!({"tree": v.tree});
        maps(v, &v.tree, most, &mut out);
        return out;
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
    if v.code.len() > most.saturating_mul(2) {
        out["code"] = cut(&v.code, 2 * most).into();
        out["code_cut"] = format!("this is only the start of {} bytes, view.read shows the rest", v.code.len()).into();
    }
    let host = Live(state, now);
    match Program::new(&v.code, v.born, &host).and_then(|p| p.view(&v.vars, &host)) {
        Ok(tree) => {
            out["buttons"] = buttons(&tree).into_iter().map(|(label, _)| label).take(60).collect();
            maps(v, &tree, most, &mut out);
            // So that an agent sees when all that a page says is that something went wrong.
            let mut said = Vec::new();
            words(&fos_json::to_value(&tree), &mut said);
            out["shows"] = cut(&said.join(" | "), 2000).into();
        }
        Err(e) => out["error"] = e.into(),
    }
    if let Some(e) = &v.error {
        out["error"] = e.as_str().into();
    }
    out
}

/// Of more markers than this, only the closest are told of, and only this much of their names, unless all was asked for.
const NEAR: usize = 20;
const NAME: usize = 60;

/// Where its maps look now, whoever moved them, and how far from there the markers are.
pub(crate) fn maps(v: &View, tree: &Node, most: usize, out: &mut Value) {
    let (near, name) = if most == usize::MAX { (most, most) } else { (NEAR, NAME) };
    tree.walk(&mut |n| {
        let Node::Map(m) = n else { return };
        let at = v.moved(m).unwrap_or_else(|| m.says());
        let its = &mut out["maps"][m.id()];
        *its = json!(Look::from(at));
        if !m.markers.is_empty() {
            its["markers_from_center"] = m.from(at).into_iter().take(near).map(|(km, m)| {
                let name = if m.label.is_empty() { format!("{:.4}, {:.4}", m.at[0], m.at[1]) } else { cut(&m.label, name) };
                match km {
                    ..1.0 => format!("{name}: {:.0} m", km * 1000.0),
                    ..10.0 => format!("{name}: {km:.1} km"),
                    _ => format!("{name}: {km:.0} km"),
                }
            }).collect();
            if m.markers.len() > near {
                its["markers_left_out"] = format!("{} more, none of them closer: view.read shows them", m.markers.len() - near).into();
            }
        }
    });
}

/// What a tree says, from top to bottom.
fn words(tree: &Value, said: &mut Vec<String>) {
    match tree {
        Value::Array(all) => all.iter().for_each(|v| words(v, said)),
        Value::Object(all) if all.get("type").is_none_or(|t| t != "button") => {
            // What a press does isn't on the page.
            for (key, v) in all.iter().filter(|(k, _)| *k != "action") {
                match v {
                    Value::String(s) if ["text", "title", "label", "value", "detail", "badge"].contains(&key.as_str()) && !s.is_empty() => said.push(s.clone()),
                    Value::Array(spans) if key == "spans" => said.extend(spans.iter().filter_map(|s| s.as_str().or(s["text"].as_str())).map(String::from)),
                    v => words(v, said),
                }
            }
        }
        _ => {}
    }
}

/// What each app can be asked to do.
pub fn actions(state: &State) -> Value {
    let host = Live(state, state.now);
    let mut out = fos_json::Map::new();
    for (name, v) in state.views.iter().filter(|(_, v)| v.error.is_none() && v.code.contains("actions")) {
        let known = Program::new(&v.code, v.born, &host).map_or(Vec::new(), |p| p.actions);
        if !known.is_empty() {
            let known = known.into_iter().map(|(action, about)| (action, Value::from(about)));
            out.insert(name.clone(), Value::Object(known.collect()));
        }
    }
    Value::Object(out)
}

/// What changed in an app's variables, in words.
pub fn explain(before: &Value, after: &Value) -> String {
    let mut said = Vec::new();
    compare(before, after, "", &mut said);
    if said.is_empty() {
        return "Nothing changed.".into();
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

fn compare(old: &Value, new: &Value, at: &str, said: &mut Vec<String>) {
    let short = |v: &Value| cut(&v.to_string(), 300);
    let inside = |step: &str| if at.is_empty() { step.to_string() } else { format!("{at}.{step}") };
    match (old, new) {
        _ if old == new => {}
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                match b.get(k) {
                    Some(new) => compare(v, new, &inside(k), said),
                    None => said.push(format!("{} = removed (was {})", inside(k), short(v))),
                }
            }
            for (k, v) in b.iter().filter(|(k, _)| !a.contains_key(k)) {
                said.push(format!("{} = {}", inside(k), short(v)));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (n, (a, b)) in a.iter().zip(b).enumerate() {
                compare(a, b, &inside(&n.to_string()), said);
            }
        }
        // When something leaves a list the rest moves up, and place by place it
        // would look as if the last one had gone.
        (Value::Array(a), Value::Array(b)) => {
            for (what, list) in [("lost", missing(a, b)), ("got", missing(b, a))] {
                if !list.is_empty() {
                    said.push(format!("{at} {what} {}", short(&list.into())));
                }
            }
        }
        _ => said.push(format!("{at} = {} (was {})", short(new), short(old))),
    }
}

/// What one list has and the other doesn't.
fn missing(from: &[Value], other: &[Value]) -> Vec<Value> {
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    for v in other {
        *left.entry(v.to_string()).or_default() += 1;
    }
    let mut gone = from.to_vec();
    gone.retain(|v| match left.get_mut(&v.to_string()) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    });
    gone
}
