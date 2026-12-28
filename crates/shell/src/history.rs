//! The History page: any moment that is kept, as it was, and a way to bring it back.
use crate::{button, card, text};
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_app::Program;
use fos_harness::{date, Hit, Live, Moment, Past, State};
use fos_ui::{Node, Shape, Text, Tone};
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
    past: Option<Then>,
    oldest: u64,
    found: Option<Vec<Hit>>,
}

struct Then {
    state: State,
    /// The view that was open.
    view: Option<String>,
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

    /// Get what was asked for, as seen on a screen. True if the page has changed.
    pub fn recall(&mut self, all: &mut dyn Past, on: u64) -> bool {
        let Some(look) = self.want.clone() else { return false };
        let oldest = all.oldest().map_or(0, |(n, _)| n);
        let here = self.state().map_or(all.present().events, |s| s.events);
        let when = match look {
            Look::Now => {
                if !all.waiting() {
                    (self.want, self.oldest, self.past, self.found) = (None, oldest, None, None);
                }
                return self.want.is_none();
            }
            Look::Find(text) => {
                let found = (!text.trim().is_empty()).then(|| all.find(&text, None, 12).0);
                if !all.waiting() {
                    (self.want, self.oldest, self.found) = (None, oldest, found);
                }
                return self.want.is_none();
            }
            Look::At(when) => Some(when),
            Look::Later => all.after(here).map(Moment::Event),
            Look::Earlier => all.before(here).map(Moment::Event),
        };
        let state = when.and_then(|w| all.past(w)).filter(|s| s.events < all.present().events);
        if all.waiting() {
            return false;
        }
        (self.want, self.oldest) = (None, oldest);
        self.past = state.map(|state| {
            let view = state.open_on(state.place(on)).map(String::from);
            Then { screen: view.as_ref().and_then(|v| screen(&state, v)), view, state }
        });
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
                    Look::At(Moment::Event(self.oldest.saturating_add(now.saturating_sub(self.oldest).saturating_mul(part) / width as u64)))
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
        let x = (shown.events.saturating_sub(self.oldest).saturating_mul(width as u64 - 12) / whole) as i32 + 6;
        let bar = |x: i32, w: i32, color: &str| Shape { rect: Some([x, BAR / 2 - 3, w, 6]), color: color.into(), radius: 3, ..Default::default() };
        let knob = Shape { circle: Some([x, BAR / 2, 8]), color: "accent".into(), ..Default::default() };
        children.push(Node::Canvas {
            width,
            height: BAR,
            background: "clear".into(),
            shapes: vec![bar(0, width, "muted"), bar(0, x, "accent"), knob],
            wide: false, stretch: false,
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
        let input = Node::Input { name: "history search".into(), label: "Search what happened".into(), placeholder: "Whole words, such as a name".into(), value: String::new(), lines: 1, place: Default::default(), rest: Default::default() };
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
        children.push(card(title, vec![Node::Text(Box::new(Text { text: lines.join("\n"), mono: true, ..Default::default() }))]));
        Node::Column { children }
    }

    /// What was different then, and buttons to bring it back.
    fn offers(&self, then: &State, now: &State) -> Vec<Node> {
        let event = then.events;
        let mut out = vec![];
        let mut back = vec![];
        if let Some((p, name)) = self.past.as_ref().and_then(|p| Some((p, p.view.as_ref()?))) {
            out.extend(p.screen.clone().map(|s| card(&format!("{name}, as it was"), vec![s])));
            back.push(button(format!("Bring {name} back like this"), json!({"do": "rewind", "event": event, "view": name})));
        }
        let (mut changed, _) = then.differs(now);
        changed.retain(|p| then.files.contains_key(p));
        for path in changed.iter().take(OFFERED) {
            let label = if now.files.contains_key(path) { format!("Bring back the old {path}") } else { format!("Bring back {path}") };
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
fn screen(s: &State, view: &str) -> Option<Node> {
    let v = s.views.get(view)?;
    let live = Live(s, s.now);
    let mut tree = if v.is_app() {
        let why = |e: String| text(e, Tone::Bad);
        Program::new(&v.code, v.born, &live).and_then(|p| p.view(&v.vars, &live)).unwrap_or_else(why)
    } else {
        v.tree.clone()
    };
    tree.still();
    Some(tree)
}
