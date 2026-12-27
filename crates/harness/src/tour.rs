//! Showing someone around. Each step waits for something that really happens,
//! whoever's idea it was, so people learn by using their own machine.
use crate::{
    state::State,
    types::{Actor, Body, Event},
};
use alloc::string::String;
use fos_app::Input;
use fos_ui::Node;
use serde::{Deserialize, Serialize};

/// What someone new does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tour {
    /// Ask for something, and get a screen.
    Ask,
    /// Use that screen by hand.
    Use,
    /// Have the agent go on from there.
    Share,
    /// Take back what it did.
    Undo,
    /// Find the conversation and the other screens.
    Look,
}

impl Tour {
    /// Where this leaves the tour.
    pub(crate) fn after(self, ev: &Event) -> Tour {
        let agent = matches!(ev.by, Actor::Agent { .. });
        match (self, &ev.body) {
            (Tour::Ask, Body::ViewOpened { .. }) if agent => Tour::Use,
            (Tour::Use, Body::AppRan { input: Input::Press(_) | Input::Key(_), .. }) if !agent => Tour::Share,
            (Tour::Use, _) if matches!(ev.by, Actor::Press { .. }) => Tour::Share,
            (
                Tour::Share,
                Body::AppChanged { .. } | Body::AppRan { .. } | Body::ViewSaved { .. } | Body::FileWritten { .. } | Body::FileEdited { .. },
            ) if agent => Tour::Undo,
            // There are many ways to take something back, so any new request will do.
            (Tour::Undo, Body::Rewound { .. } | Body::TurnStarted { .. }) => Tour::Look,
            _ => self,
        }
    }

    /// What to tell the person, and something they could ask. `open` is the view on screen.
    pub fn says(self, state: &State, open: Option<&str>) -> (&'static str, Option<&'static str>) {
        let groceries = open.is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            name.contains("grocer") || name.contains("shopping")
        });
        // A model can answer with something to read, where there's nothing to try.
        let useful = open.and_then(|name| state.views.get(name)).is_some_and(|v| {
            let mut found = v.is_app();
            v.tree.walk(&mut |n| found |= matches!(n, Node::Button { .. }));
            found
        });
        match self {
            Tour::Ask => ("Hi! Ask for anything, and I'll make it. Here are some ideas.", None),
            Tour::Use if open.is_none() => ("What you make stays. Open it from Home, and try it out.", None),
            Tour::Use if !useful => ("I can change anything I make, as often as you like.", Some("Let me tick things off here")),
            Tour::Use if groceries => ("It's yours now. Tick off something you already have.", None),
            Tour::Use => ("It's yours now. Try it out.", None),
            Tour::Share if groceries => ("I can see what you did, so we can do this together.", Some("Add what's missing for pancakes")),
            Tour::Share => ("I can see what you did, so we can do this together.", Some("Add something useful to this")),
            Tour::Undo => ("Not what you wanted? Nothing is ever lost.", Some("Take that back")),
            Tour::Look => ("The round button shows all we said, and all your screens.", None),
        }
    }
}

/// The last words, for the conversation that the last step opens.
pub(crate) fn goodbye() -> String {
    "That's all there is to it: ask, use it, change it, take it back. Type \"tour\" to see this again.".into()
}
