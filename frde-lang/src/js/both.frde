use super::*;

// WHY: a page does a change before its server has, and both have to come to the same. Nothing would say so if they didn't, so what could differ has to be found before.
pub fn refuse_changes_that_could_differ(names: &Map<(Inst, bool), String>, statics: &Map<String, u32>, calls: &Map<String, Vec<String>>) {
    let inst_of: Map<&str, Inst> = names.iter().map(|((i, _), n)| (n.as_str(), *i)).collect();
    for ((i, _), name) in names {
        let Inst::Fn(f, _) = *i else { continue };
        if ast::attr(func(f).ast.attrs, sym("change")).is_none() {
            continue;
        }
        let Some((asked_by, what)) = first_that_differs(name, statics, calls) else { continue };
        let by = asked_by.iter().rev().find_map(|n| match inst_of.get(n.as_str()) { Some(Inst::Fn(g, _)) if *g != f && !is_ours(func(*g).module) => Some(func(*g).name), _ => None });
        let (at, by) = by.map_or((func(f).name.span, String::new()), |g| (g.span, format!(", and `{}` is part of one", g.sym)));
        error(at, format!("{what}. A `#[change]` runs in the page and on the server, and both have to come to the same{by}"));
    }
}
fn first_that_differs(from: &str, statics: &Map<String, u32>, calls: &Map<String, Vec<String>>) -> Option<(Vec<String>, String)> {
    let mut seen: Set<&str> = Set::default();
    let mut todo = vec![vec![from.to_string()]];
    while let Some(path) = todo.pop() {
        for n in calls.get(path.last().unwrap()).into_iter().flatten() {
            if !seen.insert(n) {
                continue;
            }
            if let Some(what) = why_it_differs(n, statics) {
                return Some((path, what));
            }
            todo.push(path.iter().cloned().chain([n.clone()]).collect());
        }
    }
    None
}
fn why_it_differs(n: &str, statics: &Map<String, u32>) -> Option<String> {
    if let Some(s) = statics.get(n) {
        return Some(format!("`{}` can be something else in the page than on the server", konst(*s).name.sym));
    }
    let what = match n {
        "milliseconds" | "milliseconds_since_1970" => "the time is another one on the server, so give it to the change",
        "random_word" => "chance goes another way on the server, also in the order of a `HashMap` or `HashSet`. `Id::new()` and a `BTreeMap` are the same on both sides",
        "call_server" => "a change can't ask the server for anything. What follows from it on the server is an `#[effect]`",
        _ if is_shared(n) && !is_the_same_everywhere(n) => "this needs the page, and there is none on the server",
        _ => return None,
    };
    Some(what.into())
}
fn is_the_same_everywhere(n: &str) -> bool {
    [include_str!("run.js"), include_str!("words.js")].iter().any(|all| all.lines().any(|l| declared(l) == Some(n))) || made_for_numbers(n).is_some()
}
