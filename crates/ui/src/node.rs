use alloc::{format, string::String, vec::Vec};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_NODES: usize = 300;
pub const MAX_DEPTH: usize = 8;
pub const MAX_TEXT: usize = 4000;
pub const MAX_SHAPES: usize = 4000;
/// Largest canvas side and coordinate, in pixels.
const MAX_SIDE: i32 = 4000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Normal,
    Muted,
    Accent,
    Good,
    Warn,
    Bad,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub badge: String,
    #[serde(default)]
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub label: String,
    pub value: i64,
}

/// Something drawn on a canvas. One of `rect` (x, y, width, height), `circle`
/// (x, y, radius), `line` (from x, y to x, y) or `text` (with `at`) is set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect: Option<[i32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub circle: Option<[i32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<[i32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub at: [i32; 2],
    /// A tone, a common colour name, or `#rrggbb`.
    pub color: String,
    /// Of a rectangle's corners.
    pub radius: i32,
    /// Of a line.
    pub width: i32,
    /// Of text.
    pub size: i32,
    /// Whether text is centred on `at`, instead of starting there.
    pub center: bool,
}

/// The whole component vocabulary. `files`, `timers` and `file` show live
/// system state, so a saved view stays current without asking a model again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Node {
    Column { children: Vec<Node> },
    Row { children: Vec<Node> },
    Card {
        #[serde(default)]
        title: String,
        children: Vec<Node>,
    },
    Heading { text: String },
    Text {
        text: String,
        #[serde(default)]
        tone: Tone,
        #[serde(default)]
        mono: bool,
    },
    Stat {
        label: String,
        value: String,
        #[serde(default)]
        detail: String,
        #[serde(default)]
        tone: Tone,
    },
    Badge {
        text: String,
        #[serde(default)]
        tone: Tone,
    },
    Progress { label: String, value: i64 },
    Chart { label: String, points: Vec<Point> },
    List { items: Vec<Item> },
    Divider,
    Input {
        name: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        placeholder: String,
        #[serde(default)]
        value: String,
    },
    Button {
        label: String,
        #[serde(default)]
        primary: bool,
        /// A harness command. `{{field}}` inside its strings is replaced by the
        /// value of the input with that name.
        action: Value,
    },
    /// A picture. Pressing it runs `action`, for an app with the place pressed.
    Canvas {
        width: i32,
        height: i32,
        #[serde(default)]
        background: String,
        #[serde(default)]
        shapes: Vec<Shape>,
        #[serde(default, skip_serializing_if = "Value::is_null")]
        action: Value,
    },
    Files,
    Timers,
    File { path: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeError(pub String);

/// Called with an action, the form, and the place pressed.
type Press<'a> = &'a mut dyn FnMut(&Value, Value, Option<(i32, i32)>);

impl Node {
    /// Check limits and visit every button action.
    pub fn validate(&self, action_ok: &mut dyn FnMut(&Value) -> Result<(), String>) -> Result<(), TreeError> {
        let mut count = 0;
        self.check(1, &mut count, action_ok)
    }

    /// Visit everything that can be pressed: its action, what its inputs would
    /// say, and for a canvas the place in its middle.
    pub fn actions(&self, visit: Press) {
        let mut form = serde_json::Map::new();
        self.walk(&mut |n| {
            if let Node::Input { name, value, .. } = n {
                form.insert(name.clone(), Value::String(if value.is_empty() { "5".into() } else { value.clone() }));
            }
        });
        self.walk(&mut |n| match n {
            Node::Button { action, .. } => visit(action, Value::Object(form.clone()), None),
            Node::Canvas { action, width, height, .. } if !action.is_null() => {
                visit(action, Value::Null, Some((width / 2, height / 2)))
            }
            _ => {}
        });
    }

    /// The width that suits a view built around a picture, such as a game, so
    /// that it can sit in the middle. `None` if there is no picture in it.
    pub fn snug(&self) -> Option<i32> {
        let mut picture = false;
        self.walk(&mut |n| picture |= matches!(n, Node::Canvas { .. }));
        picture.then(|| self.wants().max(400))
    }

    fn wants(&self) -> i32 {
        match self {
            Node::Column { children } => children.iter().map(Node::wants).max().unwrap_or(0),
            Node::Card { children, .. } => children.iter().map(Node::wants).max().unwrap_or(0) + 32,
            Node::Row { children } => children.iter().map(|c| c.wants() + 12).sum(),
            Node::Canvas { width, .. } => *width,
            // About as wide as its text, which is close enough here.
            Node::Button { label, .. } | Node::Badge { text: label, .. } => (label.chars().count() as i32 * 9 + 28).min(400),
            _ => 130,
        }
    }

    /// Whether it's drawn as a panel of its own.
    pub fn is_card(&self) -> bool {
        matches!(self, Node::Card { .. } | Node::Stat { .. } | Node::Chart { .. })
    }

    pub fn walk<'a>(&'a self, visit: &mut dyn FnMut(&'a Node)) {
        visit(self);
        if let Node::Column { children } | Node::Row { children } | Node::Card { children, .. } = self {
            children.iter().for_each(|c| c.walk(visit));
        }
    }

    /// Turn this into a picture of itself, with nothing to press or fill in.
    pub fn still(&mut self) {
        match self {
            Node::Column { children } | Node::Row { children } | Node::Card { children, .. } => children.iter_mut().for_each(Node::still),
            Node::Button { label, .. } => *self = Node::Badge { text: core::mem::take(label), tone: Tone::Muted },
            Node::Input { label, value, .. } => {
                *self = Node::Text { text: format!("{label} {value}"), tone: Tone::Muted, mono: false }
            }
            Node::Canvas { action, .. } => *action = Value::Null,
            // By name, so that a new component has to be thought about here.
            Node::Heading { .. } | Node::Text { .. } | Node::Stat { .. } | Node::Badge { .. } | Node::Progress { .. } | Node::Chart { .. } => {}
            Node::List { .. } | Node::Divider | Node::Files | Node::Timers | Node::File { .. } => {}
        }
    }

    fn check(
        &self,
        depth: usize,
        count: &mut usize,
        action_ok: &mut dyn FnMut(&Value) -> Result<(), String>,
    ) -> Result<(), TreeError> {
        let err = |s: String| Err(TreeError(s));
        *count += 1;
        if *count > MAX_NODES {
            return err(format!("more than {MAX_NODES} components"));
        }
        if depth > MAX_DEPTH {
            return err(format!("nested deeper than {MAX_DEPTH}"));
        }
        let long = |s: &String| s.len() > MAX_TEXT;
        let too_long = match self {
            Node::Column { children } | Node::Row { children } | Node::Card { children, .. } => {
                for c in children {
                    c.check(depth + 1, count, action_ok)?;
                }
                matches!(self, Node::Card { title, .. } if long(title))
            }
            Node::Heading { text } | Node::Text { text, .. } | Node::Badge { text, .. } => long(text),
            Node::Stat { label, value, detail, .. } => long(label) || long(value) || long(detail),
            Node::Progress { label, .. } => long(label),
            Node::Chart { label, points } => {
                if points.len() > 60 {
                    return err("chart has more than 60 points".into());
                }
                long(label) || points.iter().any(|p| long(&p.label))
            }
            Node::List { items } => {
                *count += items.len();
                items.iter().any(|i| long(&i.title) || long(&i.detail) || long(&i.badge))
            }
            Node::Input { name, label, placeholder, value } => {
                if name.is_empty() || name.len() > 40 {
                    return err("input needs a name of 1 to 40 characters".into());
                }
                long(label) || long(placeholder) || long(value)
            }
            Node::Button { label, action, .. } => {
                action_ok(action).map_err(|e| TreeError(format!("button \"{label}\": {e}")))?;
                long(label)
            }
            Node::Canvas { width, height, shapes, action, .. } => {
                if !(1..=MAX_SIDE).contains(width) || !(1..=MAX_SIDE).contains(height) {
                    return err(format!("a canvas needs a width and height of 1 to {MAX_SIDE}"));
                }
                if shapes.len() > MAX_SHAPES {
                    return err(format!("a canvas can have at most {MAX_SHAPES} shapes"));
                }
                if !action.is_null() {
                    action_ok(action).map_err(|e| TreeError(format!("canvas: {e}")))?;
                }
                shapes.iter().any(|s| s.text.as_ref().is_some_and(long))
            }
            Node::File { path } => long(path),
            Node::Divider | Node::Files | Node::Timers => false,
        };
        if too_long || *count > MAX_NODES {
            return err("text or list too long".into());
        }
        Ok(())
    }
}
