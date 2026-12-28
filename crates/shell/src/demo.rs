//! What someone should know when the machine runs in a web page of ours: where
//! their words go, what answers them, and whose data it shows. The page around
//! it shows nothing of its own, so all of that is said here.
use crate::{agent::Offer, pages::{button, card, text}};
use alloc::{format, string::String, vec, vec::Vec};
use fos_ui::{Node, Tone};
use serde_json::{json, Value};

const OPENROUTER: &str = "https://openrouter.ai";
const SOURCE: &str = "https://github.com/FredericDesgreniers/frde-os";

pub struct Demo {
    /// The model, who made it, and its name at OpenRouter.
    pub model: String,
    pub maker: String,
    pub id: String,
    /// The services it can read from, as many of them ask: a text and a link.
    pub credits: Vec<(String, String)>,
    /// Whether the page can connect someone's Google account.
    pub can_connect: bool,
}

/// Something that only the web page around the machine can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outside {
    /// Open this address in a new tab.
    Open(String),
    /// Connect a Google account. The page warns what that means first.
    Connect,
    /// Erase the disk, if the person is sure.
    StartOver,
}

impl Outside {
    /// What a button below means.
    pub(crate) fn from(action: &Value) -> Option<Outside> {
        match action["open"].as_str() {
            Some(url) => Some(Outside::Open(url.into())),
            _ if action["connect"] == true => Some(Outside::Connect),
            _ => (action["start_over"] == true).then_some(Outside::StartOver),
        }
    }
}

fn link(label: &str, url: &str) -> Node {
    button(label, json!({"open": url}))
}

impl Demo {
    /// The first thing that someone new reads.
    pub(crate) fn hello(&self) -> String {
        let Demo { model, maker, .. } = self;
        format!("This is a demo. What you ask goes to {model}, an AI model by {maker}, through OpenRouter, so don't type secrets.")
    }

    pub(crate) fn offers() -> Vec<Offer> {
        vec![Offer::Start, Offer::Link("openrouter.ai", OPENROUTER), Offer::About]
    }

    /// For Home, where people find it later.
    pub(crate) fn section(&self) -> [Node; 2] {
        let note = format!("What you ask goes to {}, through OpenRouter. Don't type secrets.", self.model);
        let mut buttons = vec![button("About this demo", json!({"about": true}))];
        if self.can_connect {
            buttons.push(button("Connect Google", json!({"connect": true})));
        }
        [Node::Heading { text: "This is a demo".into() }, card("", vec![text(note, Tone::Muted), Node::Row { children: buttons }])]
    }

    pub(crate) fn page(&self) -> Vec<Node> {
        let Demo { model, maker, id, credits, .. } = self;
        let row = |children| Node::Row { children };
        let say = |s: &str| text(s, Tone::Normal);
        vec![
            Node::Heading { text: "About this demo".into() },
            card("What answers you", vec![
                say(&format!("{model}, a small AI model by {maker}. The website passes on what you ask through OpenRouter, a service that connects to many models. It only uses providers that promise to keep nothing.")),
                say("The model gets your request, the recent chat, the start of each file, and the open app. So don't type secrets."),
                say("It has a daily budget, shared by everyone. When that's used up, what you made still works."),
                row(vec![link("OpenRouter", OPENROUTER), link(model, &format!("{OPENROUTER}/{id}"))]),
            ]),
            card("Where it runs", vec![
                say("In your browser. frde_os normally boots on its own kernel. Here a web page takes the kernel's place, and the rest is the same code."),
                say("Its disk is a file in your browser, and stays on this device. Close the page at any moment, and it continues where it was."),
                row(vec![link("Source code", SOURCE), button("Start over", json!({"start_over": true}))]),
            ]),
            card("What it can reach", {
                let mut all = vec![say("Only these services. Your browser talks to them directly, so they see its address. Messages aren't delivered.")];
                // More than this don't fit next to each other.
                all.extend(credits.chunks(3).map(|some| row(some.iter().map(|(name, url)| link(name, url)).collect())));
                all
            }),
            button("Go to Home", json!({"home": true})),
        ]
    }
}
