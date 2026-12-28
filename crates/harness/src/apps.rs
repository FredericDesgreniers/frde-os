//! Apps as an agent sees them.
use crate::{state::{cut, State, View}, types::Look};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_app::{buttons, Host, Program};
use fos_ui::Node;
use fos_json::{json, Value};

/// A view in full: its tree, or an app's code, variables and buttons.
/// Variables beyond `most` bytes in total are left out by size, and code beyond twice that is cut.
pub fn describe(state: &State, name: &str, host: &dyn Host, most: usize) -> Value {
    let Some(v) = state.views.get(name) else { return Value::Null };
    if !v.is_app() {
        let mut out = json!({"tree": v.tree});
        maps(v, &v.tree, most, &mut out);
        return out;
    }
    let mut vars = v.vars.clone();
    if fos_app::length(&v.vars, most).is_none() {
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
        out["code_cut"] = format!("this is only the start of {} bytes, view.read shows the rest, and with save it puts all of it in a file", v.code.len()).into();
    }
    if let Some(path) = v.source.as_ref().filter(|p| state.files.contains_key(*p)) {
        out["source"] = path.as_str().into();
    }
    match Program::new(&v.code, v.born, host).and_then(|p| p.view(&v.vars, host)) {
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

/// What changed in an app's variables, in words.
pub fn explain(before: &Value, after: &Value) -> String {
    let mut said = Said::default();
    compare(before, after, &mut Vec::new(), &mut said);
    let Said { said, count } = said;
    if said.is_empty() {
        return "Nothing changed.".into();
    }
    let mut out = String::from("Now ");
    for (i, s) in said.iter().enumerate() {
        if i == SAID || out.len() > 1500 {
            out += &format!(" and {} more", count - i);
            break;
        }
        if i > 0 {
            out += ", ";
        }
        out += s;
    }
    out + "."
}

/// How many changes are told in full.
const SAID: usize = 12;

/// There can be very many changes, with long names, so only those that are told
/// are written. The rest is counted.
#[derive(Default)]
struct Said {
    said: Vec<String>,
    count: usize,
}
impl Said {
    fn say(&mut self, at: &[Step], what: impl FnOnce() -> String) {
        self.count += 1;
        // One more shows that there are more.
        if self.said.len() <= SAID {
            let at: Vec<String> = at.iter().map(|s| match s {
                Step::Key(k) => cut(k, 100),
                Step::Place(n) => n.to_string(),
            }).collect();
            self.said.push(format!("{} {}", cut(&at.join("."), 300), what()));
        }
    }
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Key(&'a str),
    Place(usize),
}

fn compare<'a>(old: &'a Value, new: &'a Value, at: &mut Vec<Step<'a>>, said: &mut Said) {
    let short = |v: &Value| fos_app::start(v, 300);
    match (old, new) {
        _ if old == new => {}
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                at.push(Step::Key(k));
                match b.get(k) {
                    Some(new) => compare(v, new, at, said),
                    None => said.say(at, || format!("= removed (was {})", short(v))),
                }
                at.pop();
            }
            for (k, v) in b.iter().filter(|(k, _)| !a.contains_key(k)) {
                at.push(Step::Key(k));
                said.say(at, || format!("= {}", short(v)));
                at.pop();
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (n, (a, b)) in a.iter().zip(b).enumerate() {
                at.push(Step::Place(n));
                compare(a, b, at, said);
                at.pop();
            }
        }
        // When something leaves a list the rest moves up, and place by place it
        // would look as if the last one had gone.
        (Value::Array(a), Value::Array(b)) => {
            for (what, list) in [("lost", missing(a, b)), ("got", missing(b, a))] {
                if !list.is_empty() {
                    said.say(at, || format!("{what} {}", short(&list.into())));
                }
            }
        }
        _ => said.say(at, || format!("= {} (was {})", short(new), short(old))),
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
