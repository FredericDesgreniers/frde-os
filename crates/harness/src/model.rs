use crate::{
    state::{cut, dollars, EffectState, State},
    types::*,
};
use crate::library::Extension;
use alloc::{string::{String, ToString}, vec::Vec};
use fos_json::{json, FromJson, Value};

const PREVIEW: usize = 400;
/// Memory that reading a reply may take. Far more than a model can write in one.
const MAX_REPLY: usize = 64 << 20;
/// Files to show the model. Of more, those that changed last. And timers, those that go off first.
const MAX_LISTED: usize = 60;
/// Of the conversation, this many of the last lines.
const MAX_CHAT: usize = 12;
/// Largest view tree to show the model in full.
const MAX_TREE: usize = 16 * 1024;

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

/// Everything the model sees for the next step of a turn. Built from state when
/// the call starts, so a retry after a crash sees what is true now.
pub fn model_request(state: &State, library: &[Extension], turn_id: u64) -> Value {
    let turn = state.turns.get(&turn_id);
    let preview = |s: &str| -> String { s.chars().take(PREVIEW).collect() };
    let mut files: Vec<_> = state.files.iter().collect();
    if files.len() > MAX_LISTED {
        files.sort_by_key(|(_, f)| core::cmp::Reverse(f.changed));
        files.truncate(MAX_LISTED);
    }
    let mut timers: Vec<_> = state.timers.iter().collect();
    timers.sort_by_key(|(_, t)| t.due);
    timers.truncate(MAX_LISTED);
    let ago = |at: u64| state.now.saturating_sub(at) / 1000;
    let here = state.place(turn.map_or(0, |t| t.screen));
    let open_view = state.open_on(here);
    let open = open_view.and_then(|v| state.views.get(v));
    let tree = open.filter(|v| !v.is_app()).map(|v| fos_json::to_value(&v.tree));
    let app = open_view.filter(|_| open.is_some_and(|v| v.is_app()));
    let app = app.map(|name| crate::apps::describe(state, name, state.now, MAX_TREE));
    let gone = turn.map_or(0, |t| t.gone);
    let gone = (gone > 0).then(|| alloc::format!("({gone} earlier results made way for later ones.)"));
    let results: Vec<&String> = gone.iter().chain(turn.into_iter().flat_map(|t| &t.feedback)).collect();
    let mut shown = json!({
        "turn": turn_id,
        "step": turn.map_or(0, |t| t.steps),
        // At the end of it, the request stops.
        "budget": {"spent": dollars(turn.map_or(0, |t| t.spent)), "of": dollars(state.budget)},
        "prompt": turn.map_or("", |t| &t.prompt),
        "results": results,
        "chat": state.chat.iter().rev().take(MAX_CHAT).rev()
            .map(|c| json!({"from": c.from, "text": cut(&c.text, PREVIEW), "seconds_ago": ago(c.at)})).collect::<Vec<_>>(),
        // Not through a prompt, so the chat doesn't have it.
        "by_hand": state.acts.iter()
            .map(|a| json!({"did": a.what, "changed": a.changed.join(" "), "seconds_ago": ago(a.at)})).collect::<Vec<_>>(),
        "files": files.iter()
            .map(|(p, f)| json!({"path": p, "bytes": f.content.len(), "start": preview(&f.content)})).collect::<Vec<_>>(),
        // More than are shown: `file.find` searches them all.
        "files_in_total": state.files.len(),
        "timers": timers.iter()
            .map(|(id, t)| json!({"id": id, "label": cut(&t.label, PREVIEW), "seconds_left": t.due.saturating_sub(state.now) / 1000})).collect::<Vec<_>>(),
        // `timer.find` searches them all.
        "timers_in_total": state.timers.len(),
        "views": state.views.keys().collect::<Vec<_>>(),
        "actions": crate::apps::actions(state),
        "can_install": library.iter().filter(|a| !state.views.contains_key(a.name))
            .map(|a| json!({"name": a.name, "about": a.about})).collect::<Vec<_>>(),
        "open_view": open_view,
        "open_app": app,
        "open_view_tree": tree.map(|t| match t.to_string().len() {
            0..=MAX_TREE => t,
            n => alloc::format!("({n} bytes, view.read shows them)").into(),
        }),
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
                json!({"id": id, "effect": kind})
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
    // A few bytes can take a hundred times as many once they're read.
    let memory: usize = body.bytes().map(|b| match b { b'{' => 700, b':' => 120, b',' | b'[' => 80, _ => 1 }).sum();
    if memory > MAX_REPLY {
        return Err("the reply had too much in it at once: give the rest in a next one".into());
    }
    fos_json::from_str(body).map_err(|e| alloc::format!("the reply wasn't valid: {e}"))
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

/// Check a command from an untrusted source.
pub(crate) fn parse_command(v: &Value) -> Result<Command, String> {
    fos_json::from_value(v.clone()).map_err(|e| alloc::format!("{e}"))
}
