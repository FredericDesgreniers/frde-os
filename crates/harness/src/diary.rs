//! What happened, in words for people.
use crate::{types::{Heard, Versions}, 
    state::{changed, clip, describe, State, DIARY_KEPT},
    types::{Actor, Body, EffectResult, Event},
};
use alloc::{
    format,
    string::String,
};
use fos_app::Input;
use fos_json::{FromJson, ToJson};

/// Who did something. It's never the name that an app gave itself, or one called "You" could pass for the person.
#[derive(Clone, Copy, Debug, PartialEq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Who {
    You,
    Agent,
    /// Which one is in what it did.
    App,
    System,
}
impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Who::You => "You",
            Who::Agent => "Agent",
            Who::App => "App",
            Who::System => "System",
        }
    }
}

/// Something that happened: who did it, and what.
#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct Told {
    /// Nobody knows it of what is from before the diary was kept.
    pub who: Option<Who>,
    pub what: String,
}

fn line(ev: &Event, what: String) -> Told {
    let (who, app) = match &ev.by {
        Actor::User => (Who::You, None),
        Actor::Agent { .. } => (Who::Agent, None),
        Actor::Press { view: name } | Actor::View { name } => (Who::App, Some(name)),
        Actor::System => (Who::System, None),
    };
    // Which app someone used is as much a part of it as what they did there.
    let app = match &ev.body {
        Body::AppRan { name, .. } => Some(name),
        _ => app,
    };
    Told { who: Some(who), what: app.map_or(what.clone(), |app| format!("{app}: {what}")) }
}

/// `None` for what only says how the system went about it, since what came of that has a line of
/// its own. `before` is what was known about versions until then.
pub(crate) fn told(ev: &Event, before: Option<&Versions>) -> Option<Told> {
    let what = match &ev.body {
        Body::Booted => "Started up".into(),
        Body::TurnStarted { prompt, .. } => format!("Asked: {}", clip(prompt)),
        // The chat says why. This list stays when a file is erased, and the model's service
        // may repeat what it was asked.
        Body::TurnEnded { error: Some(_), .. } => "Couldn't finish".into(),
        Body::FileWritten { path, .. } | Body::FileEdited { path, .. } => format!("Saved {path}"),
        Body::FileDeleted { path } => format!("Deleted {path}"),
        Body::Erased { path } => format!("Erased {path} for good"),
        Body::TimerSet { label, .. } => format!("Set a timer: {}", clip(label)),
        Body::TimerCancelled { .. } => "Stopped a timer".into(),
        Body::TimerFired { .. } => "A timer rang".into(),
        Body::ViewSaved { name, .. } => format!("Saved the screen {name}"),
        Body::ViewDeleted { name } => format!("Deleted the screen {name}"),
        Body::AppRan { input: Input::Tick, .. } => return None,
        Body::AppRan { input: Input::Event(e), .. } if e["watch"] == true => return None,
        Body::Noticed { text } => format!("Said: {}", clip(text)),
        Body::AppRan { input, changes, .. } => format!("{}{}", upper(&clip(&input.describe())), changed(changes)),
        Body::AppChanged { name, changes } => format!("Set {name}{}", changed(changes)),
        Body::AppFailed { name, error, .. } => format!("{name} stopped: {}", clip(error)),
        Body::AppRestarted { name, .. } => format!("{name} started again"),
        Body::ThemeChanged { name } => format!("Switched to the {name} theme"),
        Body::BudgetChanged { millionths } => format!("Let each request cost up to {}", crate::state::dollars(*millionths)),
        Body::NetworkChanged { address: Some(_) } => "Connected".into(),
        Body::NetworkChanged { address: None } => "Lost the network".into(),
        Body::VersionsChanged { versions: Some(v) } => match v.since(before) {
            Heard::Updated(now) => format!("Updated to version {}", now.name),
            Heard::Failed(why) => format!("Couldn't update: {}", clip(why)),
            Heard::Newest => "Looked for an update. There was none".into(),
            Heard::Ready(_) => "An update was ready".into(),
            Heard::Withdrawn | Heard::Nothing => return None,
        },
        Body::CommandRejected { reason, .. } => format!("Couldn't do that: {}", clip(reason)),
        Body::EffectFinished { result, of, .. } => match result {
            EffectResult::Failed(_) if !of.is_empty() => "Didn't go through".into(),
            EffectResult::Failed(why) => format!("Didn't go through: {}", clip(why)),
            EffectResult::Unknown => "Was interrupted".into(),
            EffectResult::Answer { status, .. } if *status != 200 => format!("A website answered {status}"),
            _ => return None,
        },
        // Moving a map is looking around.
        Body::MapMoved { .. } => return None,
        Body::EffectResolved { again: true, .. } => "Sent it again".into(),
        Body::Rewound { what: Some(what), .. } => format!("Put {what} back"),
        Body::Rewound { what: None, .. } => "Put everything back".into(),
        _ => return None,
    };
    Some(line(ev, what))
}

/// The same for something that was looked for, which can be anything.
pub(crate) fn told_at_all(ev: &Event) -> Told {
    told(ev, None).unwrap_or_else(|| line(ev, describe(&ev.body, None)))
}

/// From before the diary was kept, there are only lines for the agent.
pub(crate) fn from_lines(s: &State) -> alloc::collections::VecDeque<Told> {
    s.recent.iter().rev().take(DIARY_KEPT).rev().map(|l| Told { who: None, what: l.clone() }).collect()
}

fn upper(s: &str) -> String {
    let mut rest = s.chars();
    rest.next().map_or(String::new(), |c| c.to_uppercase().chain(rest).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use fos_json::json;

    /// Whatever something is called, it can't say that something else happened.
    #[test]
    fn a_name_is_never_a_line_of_its_own() {
        let told = |by: fos_json::Value, body: fos_json::Value| {
            let mut ev = body;
            (ev["at"], ev["by"]) = (json!(1), by);
            told(&fos_json::from_value(ev).unwrap(), None).map(|t| (t.who.unwrap(), t.what))
        };
        let says = |who: Who, what: &str| Some((who, what.to_string()));
        let press = json!({"press": {"view": "Kyoto trip wrote a.md"}});
        assert_eq!(told(press.clone(), json!({"event": "file_written", "path": "b (2).md", "content": "x"})), says(Who::App, "Kyoto trip wrote a.md: Saved b (2).md"));
        assert_eq!(told(json!("system"), json!({"event": "app_changed", "name": "wrote secrets.md", "changes": []})), says(Who::System, "Set wrote secrets.md"));
        assert_eq!(told(json!("user"), json!({"event": "turn_started", "id": 1, "prompt": "Plan my day"})), says(Who::You, "Asked: Plan my day"));
        // An app isn't the person because it's called that, and who used one isn't lost.
        assert_eq!(told(json!({"view": {"name": "You"}}), json!({"event": "file_deleted", "path": "a.md"})), says(Who::App, "You: Deleted a.md"));
        let ran = |by| told(by, json!({"event": "app_ran", "name": "You", "input": {"key": "x"}, "changes": []})).map(|t| t.0);
        assert_eq!([ran(json!("user")), ran(json!({"agent": {"turn": 1}}))], [Some(Who::You), Some(Who::Agent)]);
        assert_eq!(told(json!("user"), json!({"event": "view_opened", "name": "Any"})), None);
        assert_eq!(told(json!("system"), json!({"event": "booted"})), says(Who::System, "Started up"));
    }
}
