use crate::{
    state::{cut, EffectState, State, Turn},
    types::*,
};
use crate::library::Extension;
use alloc::{format, string::{String, ToString}, vec::Vec};
use serde::Deserialize;
use serde_json::{json, Value};

const PREVIEW: usize = 400;
/// Files to show the model. Of more, those that changed last.
const MAX_LISTED: usize = 60;
/// Largest view tree to show the model in full.
pub(crate) const MAX_TREE: usize = 16 * 1024;

/// Bytes of one result to show, and of all that are shown in full. The rest
/// are shortened, and then only counted: `result.read` has them.
const RESULT: usize = crate::tools::PAGE + 1024;
const RESULTS: usize = 48 << 10;
const SHORT: usize = 200;
const SHORTENED: usize = 60;
/// Files whose first words are shown.
const PREVIEWED: usize = 20;

/// What a model needs to know to run this computer. Goes before every request.
pub const INSTRUCTIONS: &str = include_str!("instructions.md");
/// What comes after them when the machine runs in a web page, which reaches less.
pub const IN_A_PAGE: &str = include_str!("in_a_page.md");

/// What a model answers with: something to say, and commands to run. A turn
/// ends when it sends no commands, or sets `done` and none is rejected.
#[derive(Debug, Default, Deserialize)]
pub struct Reply {
    #[serde(default)]
    pub say: String,
    #[serde(default)]
    pub commands: Vec<Value>,
    #[serde(default)]
    pub done: bool,
}

/// What a turn did so far, newest in full.
fn results(t: &Turn) -> Vec<Value> {
    let (mut room, mut short) = (RESULTS, SHORTENED);
    let mut out = Vec::new();
    for (i, f) in t.feedback.iter().enumerate().rev() {
        let n = t.gone + 1 + i as u64;
        let size = f.text.len().min(RESULT);
        let most = if size <= room { RESULT } else { SHORT };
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
    out.reverse();
    out
}

/// Everything the model sees for the next step of a turn. Built from state when
/// the call starts, so a retry after a crash sees what is true now. Runs no code
/// of apps: `app` is the one it looks at, and `actions` what each can be asked to do.
pub fn model_request(state: &State, library: &[Extension], turn_id: u64, app: Option<Value>, actions: Value) -> Value {
    let turn = state.turns.get(&turn_id);
    let preview = |s: &str| -> String { s.chars().take(PREVIEW).collect() };
    let mut files: Vec<_> = state.files.iter().collect();
    if files.len() > PREVIEWED {
        files.sort_by_key(|(_, f)| core::cmp::Reverse(f.changed));
        files.truncate(MAX_LISTED);
    }
    let file = |(i, (p, f)): (usize, &(&String, &crate::File))| match i < PREVIEWED {
        true => json!({"path": p, "bytes": f.content.len(), "start": preview(&f.content)}),
        false => json!({"path": p, "bytes": f.content.len()}),
    };
    let ago = |at: u64| state.now.saturating_sub(at) / 1000;
    let here = state.place(turn.map_or(0, |t| t.screen));
    let open_view = state.open_on(here);
    let open = open_view.and_then(|v| state.views.get(v));
    let tree = open.filter(|v| !v.is_app()).and_then(|v| serde_json::to_value(&v.tree).ok());
    let mut shown = json!({
        "turn": turn_id,
        "step": turn.map_or(0, |t| t.steps),
        "prompt": turn.map_or("", |t| &t.prompt),
        "plan": turn.map(|t| t.plan.as_str()).filter(|p| !p.is_empty()),
        "results": turn.map_or(Vec::new(), results),
        "chat": state.chat.iter().rev().take(12).rev()
            .map(|c| json!({"from": c.from, "text": preview(&c.text), "seconds_ago": ago(c.at)})).collect::<Vec<_>>(),
        // Not through a prompt, so the chat doesn't have it.
        "by_hand": state.acts.iter()
            .map(|a| json!({"did": a.what, "changed": a.changed.join(" "), "seconds_ago": ago(a.at)})).collect::<Vec<_>>(),
        "files": files.iter().enumerate().map(file).collect::<Vec<_>>(),
        // More than are shown: `file.find` searches them all.
        "files_in_total": state.files.len(),
        "timers": state.timers.iter()
            .map(|(id, t)| json!({"id": id, "label": t.label, "seconds_left": t.due.saturating_sub(state.now) / 1000})).collect::<Vec<_>>(),
        "views": state.views.keys().collect::<Vec<_>>(),
        "actions": actions,
        "can_install": library.iter().filter(|a| !state.views.contains_key(a.name))
            .map(|a| json!({"name": a.name, "about": a.about})).collect::<Vec<_>>(),
        "open_view": open_view,
        "open_app": app,
        "open_view_tree": tree.filter(|t| t.to_string().len() <= MAX_TREE),
        "theme": state.theme,
        "tour": state.tour.map(|t| t.says(state, open_view).0),
        "online": state.network.is_some(),
        // Interrupted partway. `effect.resolve` repeats or drops them.
        "unsettled": state.effects.iter().filter(|(_, e)| e.state == EffectState::Unknown)
            .map(|(id, e)| json!({"id": id, "effect": if e.hidden { json!(e.what()) } else { json!(e.kind) }})).collect::<Vec<_>>(),
        "now": state.now,
    });
    if state.screens.len() > 1 {
        shown["screens"] = state.screens.iter()
            .map(|(n, s)| json!({"screen": n, "open_view": s.open, "asked_here": *n == here})).collect();
    }
    shown
}

/// Parse a reply, tolerating a fenced code block or text around the JSON.
pub(crate) fn parse_reply(text: &str) -> Result<Reply, String> {
    let body = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if a < b => &text[a..=b],
        _ => return Err("the reply wasn't a JSON object".into()),
    };
    let (mut inside, mut escaped, mut parts) = (false, false, 0);
    for c in body.bytes() {
        match c {
            _ if escaped => escaped = false,
            b'\\' => escaped = inside,
            b'"' => inside = !inside,
            b'{' | b'[' if !inside => parts += 1,
            _ => {}
        }
    }
    if parts > MAX_PARTS {
        return Err("the reply has too many parts. Large data belongs in a file, or let a script make it".into());
    }
    // Only where, because the error itself quotes the reply, and that may quote a file.
    let wrong = |e: serde_json::Error| {
        let what = if e.is_data() { "doesn't fit: `say` is a text, `commands` a list and `done` true or false, each at most once" } else { "isn't valid JSON" };
        alloc::format!("the reply {what}. It went wrong at line {}, column {}", e.line(), e.column())
    };
    serde_json::from_str(body).map_err(wrong)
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
    (0..12).find_map(|cut| serde_json::from_str(&alloc::format!("\"{}\"", said.get(..said.len().checked_sub(cut)?)?)).ok())
}

/// Check a command from an untrusted source. What's wrong may quote any of it.
pub(crate) fn parse_command(v: &Value) -> Result<Command, String> {
    serde_json::from_value(v.clone()).map_err(|e| fos_app::start(&e, 2000))
}
