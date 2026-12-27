//! The History page: any moment that is kept, as it was, and a way to bring it back.
use crate::{button, card, text};
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_app::Program;
use fos_harness::{date, Hit, Live, Moment, Runtime, State, FILES_LISTED};
use fos_log::BlockDevice;
use fos_ui::{Node, Shape, Tone};
use serde_json::{json, Value};

const LINES: usize = 40;
/// Buttons for files that were different then.
const OFFERED: usize = 6;
const BAR: i32 = 28;

/// What someone wants to see.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Now,
    At(Moment),
    /// The next thing that happened, or the one before.
    Later,
    Earlier,
    Find(String),
}

#[derive(Default)]
pub struct History {
    want: Option<Look>,
    /// The moment on the page. `None` is now.
    past: Option<Past>,
    oldest: u64,
    found: Option<Vec<Hit>>,
}

struct Past {
    state: State,
    /// The screen as it was, with nothing to press.
    screen: Option<Node>,
}

impl History {
    pub fn see(&mut self, look: Look) {
        self.want = Some(look);
    }

    /// The state that the page is about, if it's in the past.
    pub fn state(&self) -> Option<&State> {
        self.past.as_ref().map(|p| &p.state)
    }

    /// Get what was asked for. True if the page has changed.
    pub fn recall<D: BlockDevice>(&mut self, rt: &mut Runtime<D>) -> bool {
        let Some(look) = self.want.take() else { return false };
        self.oldest = rt.oldest().map_or(0, |(n, _)| n);
        let here = self.state().map_or(rt.state().events, |s| s.events);
        let when = match look {
            Look::Now => {
                (self.past, self.found) = (None, None);
                return true;
            }
            Look::Find(text) => {
                self.found = (!text.trim().is_empty()).then(|| rt.find(&text, None, 12).0);
                return true;
            }
            Look::At(when) => Some(when),
            Look::Later => rt.after(here).map(Moment::Event),
            // Right before the last thing on the list.
            Look::Earlier => {
                let last = self.state().unwrap_or(rt.state()).recent_at.back().copied();
                Some(Moment::Event(last.unwrap_or(0).min(here).saturating_sub(1).max(self.oldest)))
            }
        };
        let state = when.and_then(|w| rt.past(w)).filter(|s| s.events < rt.state().events);
        self.past = state.map(|state| Past { screen: screen(&state), state });
        true
    }

    /// `at` is where on the timeline someone pressed.
    pub fn action(&mut self, action: &Value, at: Option<(i32, i32)>, now: u64, field: impl Fn(&str) -> String) -> bool {
        let look = match &action["see"] {
            Value::Number(n) => Look::At(Moment::Event(n.as_u64().unwrap_or(0))),
            Value::String(s) => match (s.as_str(), at) {
                ("earlier", _) => Look::Earlier,
                ("later", _) => Look::Later,
                ("find", _) => Look::Find(field("history search")),
                ("line", Some((x, _))) => {
                    let width = action["width"].as_i64().unwrap_or(1).max(1);
                    let part = (x as i64).clamp(0, width) as u64;
                    Look::At(Moment::Event(self.oldest + (now - self.oldest.min(now)) * part / width as u64))
                }
                _ => Look::Now,
            },
            _ => return false,
        };
        self.see(look);
        true
    }

    pub fn page(&self, now: &State, width: i32) -> Node {
        let shown = self.state().unwrap_or(now);
        let mut children = vec![Node::Heading { text: "History".into() }];
        let place = match &self.past {
            None => "This is now. Go back with the left arrow key, or press the line.".to_string(),
            Some(p) => format!("This is how it was on {}, after event {} of {}.", date(p.state.now), p.state.events, now.events),
        };
        children.push(text(place, if self.past.is_some() { Tone::Accent } else { Tone::Muted }));

        let whole = now.events.saturating_sub(self.oldest).max(1);
        let x = ((shown.events.saturating_sub(self.oldest)) * (width as u64 - 12) / whole) as i32 + 6;
        let bar = |x: i32, w: i32, color: &str| Shape { rect: Some([x, BAR / 2 - 3, w, 6]), color: color.into(), radius: 3, ..Default::default() };
        let knob = Shape { circle: Some([x, BAR / 2, 8]), color: "accent".into(), ..Default::default() };
        children.push(Node::Canvas {
            width,
            height: BAR,
            background: "clear".into(),
            shapes: vec![bar(0, width, "muted"), bar(0, x, "accent"), knob],
            action: json!({"see": "line", "width": width}),
        });
        let mut steps = vec![button("Earlier", json!({"see": "earlier"}))];
        if self.past.is_some() {
            steps.push(button("Later", json!({"see": "later"})));
            steps.push(button("Back to now", json!({"see": "now"})));
        }
        children.push(Node::Row { children: steps });

        if let Some(p) = &self.past {
            children.extend(self.offers(&p.state, now));
        }
        let input = Node::Input { name: "history search".into(), label: "Search what happened".into(), placeholder: "Whole words, such as a name".into(), value: String::new() };
        let mut search = vec![Node::Row { children: vec![input, button("Search", json!({"see": "find"}))] }];
        for h in self.found.iter().flatten() {
            search.push(button(format!("{}: {}", date(h.at), h.line), json!({"see": h.event})));
        }
        if self.found.as_ref().is_some_and(Vec::is_empty) {
            search.push(text("Nothing found.", Tone::Muted));
        }
        children.push(card("", search));
        let lines: Vec<&str> = shown.recent.iter().rev().take(LINES).map(String::as_str).collect();
        let title = if self.past.is_some() { "What had just happened, newest first" } else { "What just happened, newest first" };
        children.push(card(title, vec![Node::Text { text: lines.join("\n"), tone: Tone::Normal, mono: true }]));
        Node::Column { children }
    }

    /// What was different then, and buttons to bring it back.
    fn offers(&self, then: &State, now: &State) -> Vec<Node> {
        let event = then.events;
        let mut out = vec![];
        let mut back = vec![];
        if let (Some(name), Some(p)) = (&then.open_view, &self.past) {
            out.extend(p.screen.clone().map(|s| card(&format!("{name}, as it was"), vec![s])));
            back.push(button(format!("Bring {name} back like this"), json!({"do": "rewind", "event": event, "view": name})));
        }
        let changed: Vec<&String> = then
            .files
            .iter()
            .filter(|(p, f)| now.files.get(*p).is_none_or(|n| n.content != f.content))
            .map(|(p, _)| p)
            .take(FILES_LISTED)
            .collect();
        for path in changed.iter().take(OFFERED) {
            let label = if now.files.contains_key(*path) { format!("Bring back the old {path}") } else { format!("Bring back {path}") };
            back.push(button(label, json!({"do": "rewind", "event": event, "file": path})));
        }
        if changed.len() > OFFERED {
            out.push(text(format!("{} files were different then.", changed.len()), Tone::Muted));
        }
        back.push(button("Bring everything back", json!({"do": "rewind", "event": event})));
        out.extend(back.chunks(3).map(|c| Node::Row { children: c.to_vec() }));
        out
    }
}

/// The view that was open, drawn from the state then.
fn screen(s: &State) -> Option<Node> {
    let v = s.views.get(s.open_view.as_ref()?)?;
    let live = Live(s, s.now);
    let mut tree = if v.is_app() {
        let why = |e: String| text(e, Tone::Bad);
        Program::new(&v.code, v.born, &live).and_then(|p| p.view(&v.vars, &live)).unwrap_or_else(why)
    } else {
        v.tree.clone()
    };
    still(&mut tree);
    Some(tree)
}

/// Take away everything that can be used.
fn still(n: &mut Node) {
    match n {
        Node::Column { children } | Node::Row { children } | Node::Card { children, .. } => children.iter_mut().for_each(still),
        Node::Button { label, .. } => *n = Node::Badge { text: core::mem::take(label), tone: Tone::Muted },
        Node::Input { label, value, .. } => *n = text(format!("{label} {value}"), Tone::Muted),
        Node::Canvas { action, .. } => *action = Value::Null,
        _ => {}
    }
}
