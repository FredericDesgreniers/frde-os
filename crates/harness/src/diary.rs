//! What happened, in words for people.
use crate::{
    state::{changed, clip, describe, State, DIARY_KEPT},
    types::{Actor, Body, EffectResult, Event},
};
use alloc::{
    format,
    string::{String, ToString},
};
use fos_app::Input;
use serde::{Deserialize, Serialize};

/// Something that happened: who did it, and what.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub who: String,
    pub what: String,
}

fn who(by: &Actor) -> &str {
    match by {
        Actor::User => "You",
        Actor::Agent { .. } => "Agent",
        Actor::Press { view: name } | Actor::View { name } => name,
        Actor::System => "System",
    }
}

/// `None` for what only says how the system went about it, since what came of that has a line of
/// its own.
pub(crate) fn told(ev: &Event) -> Option<Told> {
    let what = match &ev.body {
        Body::Booted => "Started up".into(),
        Body::TurnStarted { prompt, .. } => format!("Asked: {}", clip(prompt)),
        Body::TurnEnded { error: Some(why), .. } => format!("Couldn't finish: {}", clip(why)),
        Body::FileWritten { path, .. } | Body::FileEdited { path, .. } => format!("Saved {path}"),
        Body::FileDeleted { path } => format!("Deleted {path}"),
        Body::Erased { path } => format!("Erased {path} for good"),
        Body::TimerSet { label, .. } => format!("Set a timer: {}", clip(label)),
        Body::TimerCancelled { .. } => "Stopped a timer".into(),
        Body::TimerFired { .. } => "A timer rang".into(),
        Body::ViewSaved { name, .. } => format!("Saved the screen {name}"),
        Body::ViewDeleted { name } => format!("Deleted the screen {name}"),
        Body::AppRan { input: Input::Tick, .. } => return None,
        Body::AppRan { input, changes, .. } => format!("{}{}", upper(&clip(&input.describe())), changed(changes)),
        Body::AppChanged { name, changes } => format!("Set {name}{}", changed(changes)),
        Body::AppFailed { name, error, .. } => format!("{name} stopped: {}", clip(error)),
        Body::AppRestarted { name, .. } => format!("{name} started again"),
        Body::ThemeChanged { name } => format!("Switched to the {name} theme"),
        Body::NetworkChanged { address: Some(_) } => "Connected".into(),
        Body::NetworkChanged { address: None } => "Lost the network".into(),
        Body::CommandRejected { reason, .. } => format!("Couldn't do that: {}", clip(reason)),
        Body::EffectFinished { result, .. } => match result {
            EffectResult::Failed(why) => format!("Didn't go through: {}", clip(why)),
            EffectResult::Unknown => "Was interrupted".into(),
            EffectResult::Answer { status, .. } if *status != 200 => format!("A website answered {status}"),
            _ => return None,
        },
        Body::EffectResolved { again: true, .. } => "Sent it again".into(),
        Body::Rewound { what: Some(what), .. } => format!("Put {what} back"),
        Body::Rewound { what: None, .. } => "Put everything back".into(),
        _ => return None,
    };
    // Which app someone used is as much a part of it as what they did there.
    let who = match &ev.body {
        Body::AppRan { name, .. } => name,
        _ => who(&ev.by),
    };
    Some(Told { who: who.to_string(), what })
}

/// The same for something that was looked for, which can be anything.
pub(crate) fn told_at_all(ev: &Event) -> Told {
    told(ev).unwrap_or_else(|| Told { who: who(&ev.by).to_string(), what: describe(&ev.body, None) })
}

/// From before the diary was kept, there are only lines for the agent.
pub(crate) fn from_lines(s: &State) -> alloc::collections::VecDeque<Told> {
    s.recent.iter().rev().take(DIARY_KEPT).rev().map(|l| Told { who: String::new(), what: l.clone() }).collect()
}

fn upper(s: &str) -> String {
    let mut rest = s.chars();
    rest.next().map_or(String::new(), |c| c.to_uppercase().chain(rest).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Whatever something is called, it can't say that something else happened.
    #[test]
    fn a_name_is_never_a_line_of_its_own() {
        let told = |by: serde_json::Value, body: serde_json::Value| {
            let mut ev = body;
            (ev["at"], ev["by"]) = (json!(1), by);
            told(&serde_json::from_value(ev).unwrap()).map(|t| (t.who, t.what))
        };
        let says = |who: &str, what: &str| Some((who.to_string(), what.to_string()));
        let press = json!({"press": {"view": "Kyoto trip wrote a.md"}});
        assert_eq!(told(press.clone(), json!({"event": "file_written", "path": "b (2).md", "content": "x"})), says("Kyoto trip wrote a.md", "Saved b (2).md"));
        assert_eq!(told(json!("system"), json!({"event": "app_changed", "name": "wrote secrets.md", "changes": []})), says("System", "Set wrote secrets.md"));
        assert_eq!(told(json!("user"), json!({"event": "turn_started", "id": 1, "prompt": "Plan my day"})), says("You", "Asked: Plan my day"));
        assert_eq!(told(json!("user"), json!({"event": "view_opened", "name": "Any"})), None);
        assert_eq!(told(json!("system"), json!({"event": "booted"})), says("System", "Started up"));
    }
}
