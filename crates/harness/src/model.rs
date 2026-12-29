use crate::{
    state::{cut, dollars, EffectState, State, Turn, PREVIEWED},
    types::*,
};
use crate::library::Extension;
use alloc::{format, string::{String, ToString}, vec::Vec};
use fos_json::{json, FromJson, Value};

const PREVIEW: usize = 400;
/// Memory that reading a reply may take. Far more than a model can write in one.
const MAX_REPLY: usize = 64 << 20;
/// Files to show the model. Of more, those that changed last. And timers, those that go off first.
const MAX_LISTED: usize = 60;
/// Of the conversation, this many of the last lines.
const MAX_CHAT: usize = 12;
/// Largest view tree to show the model in full.
pub(crate) const MAX_TREE: usize = 16 * 1024;

/// Bytes of all results that are shown in full, apart from the last one. The rest are
/// shortened, and then only counted: `result.read` has them.
const RESULTS: usize = 64 << 10;
const SHORT: usize = 200;
const SHORTENED: usize = 60;

/// What a model needs to know to run this computer. Goes before every request.
pub const INSTRUCTIONS: &str = include_str!("instructions.md");
/// What comes after them when the machine runs in a web page, which reaches less.
pub const IN_A_PAGE: &str = include_str!("in_a_page.md");

/// What a model answers with: something to say, and commands to run. A turn
/// ends when it sends no commands, or sets `done` and none is rejected.
#[derive(Debug, Default, FromJson)]
pub struct Reply {
    #[json(default)]
    pub say: String,
    #[json(default)]
    pub commands: Vec<Value>,
    #[json(default)]
    pub done: bool,
}

/// What a turn did so far, newest in full.
fn results(t: &Turn) -> Vec<Value> {
    let (mut room, mut short) = (RESULTS, SHORTENED);
    let mut out = Vec::new();
    for (i, f) in t.feedback.iter().enumerate().rev() {
        let n = t.gone + 1 + i as u64;
        let size = f.text.len();
        let most = if size <= room || out.is_empty() { usize::MAX } else { SHORT };
        // Once one didn't fit, older ones are short too, so that it's clear where it ends.
        room = room.saturating_sub(size);
        if most == SHORT {
            if short == 0 {
                out.push(json!({"n": n, "result": format!("results up to this one are left out here: result.read has them from {}", t.gone + 1)}));
                break;
            }
            short -= 1;
        }
        let mut row = json!({"n": n, "result": cut(&f.text, most)});
        if !f.did.is_empty() {
            row["did"] = f.did.as_str().into();
        }
        if f.text.len() > most {
            row["more"] = format!("this is only the start of {} bytes: result.read has the rest", f.text.len()).into();
        }
        out.push(row);
    }
    if t.gone > 0 {
        out.push(json!({"result": format!("{} earlier results made way for later ones", t.gone)}));
    }
    out.reverse();
    out
}

/// Everything the model sees for the next step of a turn. Built from state when
/// the call starts, so a retry after a crash sees what is true now. Runs no code
/// of apps: `app` is the one it looks at, and `actions` what each can be asked to do.
pub fn model_request(state: &State, library: &[Extension], turn_id: u64, app: Option<Value>, actions: Value) -> Value {
    let turn = state.turns.get(&turn_id);
    let preview = |s: &str| -> String { s.chars().take(PREVIEW).collect() };
    let mut files = state.latest_files();
    files.truncate(MAX_LISTED);
    let file = |(i, (p, f)): (usize, &(&String, &crate::File))| match i < PREVIEWED {
        true => json!({"path": p, "bytes": f.content.len(), "start": preview(&f.content)}),
        false => json!({"path": p, "bytes": f.content.len()}),
    };
    let mut timers: Vec<_> = state.timers.iter().collect();
    timers.sort_by_key(|(_, t)| t.due);
    timers.truncate(MAX_LISTED);
    let ago = |at: u64| state.now.saturating_sub(at) / 1000;
    let here = state.place(turn.map_or(0, |t| t.screen));
    let open_view = state.open_on(here);
    let open = open_view.and_then(|v| state.views.get(v));
    let tree = open.filter(|v| !v.is_app()).map(|v| fos_json::to_value(&v.tree));
    let mut shown = json!({
        "turn": turn_id,
        "step": turn.map_or(0, |t| t.steps),
        // At the end of it, the request stops.
        "budget": {"spent": dollars(turn.map_or(0, |t| t.spent)), "of": dollars(state.budget)},
        "prompt": turn.map_or("", |t| &t.prompt),
        "plan": turn.map(|t| t.plan.as_str()).filter(|p| !p.is_empty()),
        "results": turn.map_or(Vec::new(), results),
        "chat": state.chat.iter().rev().take(MAX_CHAT).rev()
            .map(|c| {
                let mut text = cut(&c.text, PREVIEW);
                if c.earlier > 0 {
                    text += &format!(" ({} earlier from this app, which history has)", c.earlier);
                }
                json!({"from": c.from, "text": text, "seconds_ago": ago(c.at)})
            }).collect::<Vec<_>>(),
        // Not through a prompt, so the chat doesn't have it.
        "by_hand": state.acts.iter()
            .map(|a| json!({"did": a.what, "changed": a.changed.join(" "), "seconds_ago": ago(a.at)})).collect::<Vec<_>>(),
        "files": files.iter().enumerate().map(file).collect::<Vec<_>>(),
        // More than are shown: `file.find` searches them all.
        "files_in_total": state.files.len(),
        "timers": timers.iter()
            .map(|(id, t)| json!({"id": id, "label": cut(&t.label, PREVIEW), "seconds_left": t.due.saturating_sub(state.now) / 1000})).collect::<Vec<_>>(),
        // `timer.find` searches them all.
        "timers_in_total": state.timers.len(),
        "views": state.views.keys().collect::<Vec<_>>(),
        "actions": actions,
        "can_install": library.iter().filter_map(|a| match state.views.get(a.name) {
            None => Some(json!({"name": a.name, "about": a.about})),
            Some(v) if v.newer => Some(json!({"name": a.name, "about": "it's installed, but this is a newer version. Installing it replaces the code there, so only when the person wants it"})),
            Some(_) => None,
        }).collect::<Vec<_>>(),
        "open_view": open_view,
        "open_app": app,
        "open_view_tree": tree.map(|t| match t.to_string().len() {
            0..=MAX_TREE => t,
            n => alloc::format!("({n} bytes, view.read shows them)").into(),
        }),
        "version": state.versions.as_ref().map(|v| json!({"now": v.now, "ready": v.ready, "updating": state.updating})),
        "theme": state.theme,
        "tour": state.tour.map(|t| t.says(state, open_view).0),
        "online": state.network.is_some(),
        // Interrupted partway. `effect.resolve` repeats or drops them.
        "unsettled": state.effects.iter().filter(|(_, e)| e.state == EffectState::Unknown)
            .map(|(id, e)| {
                let mut kind = e.kind.clone();
                if let EffectKind::Web(w) = &mut kind {
                    w.body = cut(&w.body, 1000);
                }
                json!({"id": id, "effect": if e.hidden { json!(e.what()) } else { json!(kind) }})
            }).collect::<Vec<_>>(),
        "now": state.now,
    });
    if let Some(v) = open.filter(|v| !v.is_app()) {
        let mut its = json!({});
        crate::apps::maps(v, &v.tree, MAX_TREE, &mut its);
        // Most views have none, and then there is nothing to say.
        if let Some(maps) = its.get_mut("maps") {
            shown["open_view_maps"] = maps.take();
        }
    }
    let layout = state.layout_on(here);
    if layout.is_split() {
        shown["layout"] = json!(layout);
    }
    if state.screens.len() > 1 {
        shown["screens"] = state.screens.iter()
            .map(|(n, s)| {
                let mut one = json!({"screen": n, "open_view": s.open, "asked_here": *n == here});
                let layout = s.layout();
                if layout.is_split() {
                    one["layout"] = json!(layout);
                }
                one
            }).collect();
    }
    shown
}

/// Parse a reply, tolerating a fenced code block or text around the JSON.
pub(crate) fn parse_reply(text: &str) -> Result<Reply, String> {
    let body = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if a < b => &text[a..=b],
        _ => return Err("the reply wasn't a JSON object".into()),
    };
    // A few bytes can take a hundred times as many once they're read.
    let memory: usize = body.bytes().map(|b| match b { b'{' => 700, b':' => 120, b',' | b'[' => 80, _ => 1 }).sum();
    if memory > MAX_REPLY {
        return Err("the reply had too much in it at once: give the rest in a next one".into());
    }
    // Only where, because the error itself quotes the reply, and that may quote a file.
    let wrong = |e: fos_json::Error| {
        let (line, column) = e.place().unwrap_or((1, 1));
        alloc::format!("the reply isn't JSON of the right form: `say` is a text, `commands` a list and `done` true or false, each at most once. It went wrong at line {line}, column {column}")
    };
    fos_json::from_str(body).map_err(wrong)
}

/// What a step cost, in millionths of a dollar. Whoever asks the model for us says so in a last line,
/// as in `cost 0.0012`. A model that writes one itself changes nothing then, because theirs comes after it.
pub(crate) fn cost(text: &str) -> u64 {
    let said = text.lines().next_back().and_then(|l| l.strip_prefix("cost "));
    let dollars = said.and_then(|c| c.trim().parse().ok()).filter(|d: &f64| d.is_finite() && *d >= 0.0);
    dollars.map_or(STEP_GUESS, |d| millionths(d).max(STEP_LEAST))
}

/// What an answer says, as far as it has come. Only if that is the first thing
/// in it, which is what we ask for: anything else could be part of a command.
pub(crate) fn said_so_far(text: &str) -> Option<String> {
    let (_, body) = text.split_once('{')?;
    let said = body.trim_start().strip_prefix("\"say\"")?.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut escaped = false;
    let end = said.find(|c| {
        let ends = c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
        ends
    });
    let said = &said[..end.unwrap_or(said.len())];
    // It may break off inside an escape. The longest is a pair of `\u1234`.
    (0..12).find_map(|cut| fos_json::from_str(&alloc::format!("\"{}\"", said.get(..said.len().checked_sub(cut)?)?)).ok())
}

/// Check a command from an untrusted source. What's wrong may quote any of it.
pub(crate) fn parse_command(v: &Value) -> Result<Command, String> {
    fos_json::from_value(v.clone()).map_err(|e| fos_app::start(&e, 2000))
}
