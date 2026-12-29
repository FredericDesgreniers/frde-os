use crate::{draw::CURVE, icon_names, Map, Picture, prim::{unknown, Frame, Icon, Place, Rest, Size, Text}, Theme};
use alloc::{boxed::Box, format, string::{String, ToString}, vec::Vec};
use fos_json::{FromJson, ToJson, Value};

/// What a page shows at once, so that it's laid out in well under a tenth of a second.
pub const MAX_NODES: usize = 10_000;
pub const MAX_DEPTH: usize = 14;
/// Bytes, of all text in a view together.
pub const MAX_TEXT: usize = 512 << 10;
/// The most of the text in a box that is its name, if it has no label.
const MAX_NAME: usize = 200;
pub const MAX_SHAPES: usize = 4000;
/// Points along all paths and arcs of a view. Each becomes many when it's drawn as a thick line.
pub const MAX_POINTS: usize = 20_000;
/// Each is a large picture of its own.
const MAX_MAPS: usize = 4;
/// Largest canvas side and coordinate, in pixels.
const MAX_SIDE: i32 = 4000;
/// How wide a page gets on a large screen, and how wide one can ask to be.
const PAGE: i32 = 1080;
const WIDEST: i32 = 2000;
/// A page this wide has room for something at its side.
const BESIDE: i32 = 900;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Normal,
    Muted,
    Accent,
    Good,
    Warn,
    Bad,
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct Item {
    pub title: String,
    #[json(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[json(default, skip_serializing_if = "String::is_empty")]
    pub badge: String,
    #[json(default)]
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct Point {
    pub label: String,
    pub value: i64,
}

/// Something drawn on a canvas. One of `rect` (x, y, width, height), `circle`
/// (x, y, radius), `line` (from x, y to x, y), `path` (a list of x, y), `arc` (x,
/// y, radius, and from and to in degrees, clockwise from the top) or `text`
/// (with `at`) is set.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct Shape {
    #[json(skip_serializing_if = "Option::is_none")]
    pub rect: Option<[i32; 4]>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub circle: Option<[i32; 3]>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub line: Option<[i32; 4]>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub path: Option<Vec<[i32; 2]>>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub arc: Option<[i32; 5]>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub at: [i32; 2],
    /// A tone, a common colour name, or `#rrggbb`.
    pub color: String,
    /// Of a rectangle's corners.
    pub radius: i32,
    /// Of a line, a path or an arc. Without one, a path or an arc is filled in.
    pub width: i32,
    /// Whether a path is a curve through its points.
    #[json(skip_serializing_if = "core::ops::Not::not")]
    pub smooth: bool,
    /// Of text.
    pub size: i32,
    /// Whether text is centred on `at`, instead of starting there.
    pub center: bool,
}

impl Shape {
    /// About how many points its outline has.
    fn points(&self) -> usize {
        let path = self.path.as_ref().map_or(0, Vec::len) * if self.smooth { CURVE as usize } else { 1 };
        path + self.arc.map_or(0, |[.., from, to]| from.abs_diff(to).min(360) as usize / 2 + 1)
    }
}

/// The whole component vocabulary. A box, text, an icon, an input and a canvas are
/// what everything is made of. The others are shorter ways to write a common use
/// of those, and `preset.rs` says which. `files`, `timers` and `file` show live
/// system state, so a saved view stays current without asking a model again.
#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
#[json(tag = "type", rename_all = "lowercase", first = "in_full")]
pub enum Node {
    #[json(rename = "box")]
    Frame(Box<Frame>),
    Icon(Icon),
    Column { children: Vec<Node> },
    Row { children: Vec<Node> },
    Card {
        #[json(default)]
        title: String,
        children: Vec<Node>,
    },
    Heading { text: String },
    Text(Box<Text>),
    /// Text as language models write it, with its marks shown as what they mean.
    Markdown {
        text: String,
        /// Words that someone looks for. They stand out, and a page with `follow` opens at the first.
        #[json(default, skip_serializing_if = "String::is_empty")]
        mark: String,
    },
    Stat {
        label: String,
        value: String,
        #[json(default)]
        detail: String,
        #[json(default)]
        tone: Tone,
    },
    Badge {
        text: String,
        #[json(default)]
        tone: Tone,
    },
    Progress { label: String, value: i64 },
    Chart { label: String, points: Vec<Point> },
    List { items: Vec<Item> },
    Divider,
    Input {
        name: String,
        #[json(default)]
        label: String,
        #[json(default)]
        placeholder: String,
        #[json(default)]
        value: String,
        /// How many lines of it show. With more than one, Enter starts a new line.
        #[json(default, skip_serializing_if = "none")]
        lines: i32,
        /// Enter is for when it's done, also with more lines. Shift+Enter starts a new one.
        #[json(default, skip_serializing_if = "core::ops::Not::not")]
        send: bool,
        /// Whoever comes to it by pressing something can type at once.
        #[json(default, skip_serializing_if = "core::ops::Not::not")]
        focus: bool,
        #[json(flatten)]
        place: Box<Place>,
        #[json(flatten, skip_serializing)]
        rest: Rest,
    },
    Button {
        label: String,
        #[json(default)]
        primary: bool,
        /// A harness command. `{{field}}` inside its strings is replaced by the
        /// value of the input with that name.
        action: Value,
    },
    /// A picture. Pressing it runs `action`, for an app with the place pressed.
    Canvas {
        width: i32,
        height: i32,
        #[json(default)]
        background: String,
        #[json(default)]
        shapes: Vec<Shape>,
        /// As wide as there is room for, instead of `width`, which then only says
        /// how many units that is.
        #[json(default, skip_serializing_if = "core::ops::Not::not")]
        stretch: bool,
        /// The same, but it keeps its height. Things move apart, and keep their size.
        #[json(default, skip_serializing_if = "core::ops::Not::not")]
        wide: bool,
        #[json(default, skip_serializing_if = "Value::is_null")]
        action: Value,
    },
    /// Streets and places, with what someone puts on them.
    Map(Box<Map>),
    /// A photo, a screenshot or another picture that is somewhere else.
    Picture(Box<Picture>),
    Files,
    Timers,
    File { path: String },
}

fn none(lines: &i32) -> bool {
    *lines == 0
}

/// Two shorter ways to write a box: by the name of its flow, and as the look of a
/// single text or icon, which then has a box around it.
fn in_full(mut v: Value) -> Value {
    let Some(o) = v.as_object_mut() else { return v };
    let kind = o.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    // Without anything else they are the older components of that name.
    let plain = o.keys().all(|k| matches!(k.as_str(), "type" | "children" | "title"));
    match kind.as_str() {
        "grid" | "wrap" | "layers" => {}
        "row" | "column" if !plain => {}
        "text" | "icon" if LOOK.iter().any(|k| o.contains_key(k)) => {
            let mut around = fos_json::Map::new();
            around.insert("type".into(), "box".into());
            around.insert("justify".into(), "center".into());
            if kind == "text" && o.contains_key("action") && !o.contains_key("align") {
                o.insert("align".into(), "center".into());
            }
            if kind == "icon" {
                around.insert("align".into(), "center".into());
            }
            for k in LOOK.iter().chain(&["width", "height", "min", "max", "x", "y", "col", "row"]) {
                if let Some(v) = o.remove(k) {
                    around.insert((*k).into(), v);
                }
            }
            around.insert("children".into(), Value::Array(alloc::vec![v]));
            return Value::Object(around);
        }
        _ => return v,
    }
    o.insert("type".into(), "box".into());
    o.insert("flow".into(), kind.into());
    v
}
/// What only a box has, but a text or an icon is often given.
const LOOK: [&str; 7] = ["pad", "fill", "border", "radius", "action", "label", "ratio"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeError(pub String);

/// What a view has so far.
#[derive(Default)]
struct Count {
    text: usize,
    nodes: usize,
    points: usize,
    maps: Vec<String>,
}

/// Called with an action, the form, and the place pressed.
type Press<'a> = &'a mut dyn FnMut(&Value, Value, Option<At>);

/// Where something was pressed: how far across and down a canvas, or at which latitude and longitude of a map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Canvas(i32, i32),
    Map(f64, f64),
}

impl Node {
    pub fn text(text: impl Into<String>, tone: Tone) -> Node {
        Node::Text(Box::new(Text { text: text.into(), tone, ..Default::default() }))
    }

    pub fn children(&self) -> &[Node] {
        match self {
            Node::Frame(f) => &f.children,
            Node::Column { children } | Node::Row { children } | Node::Card { children, .. } => children,
            _ => &[],
        }
    }

    /// What pressing this does, and what that is called. A canvas isn't one of
    /// these, since there it matters where.
    pub fn press(&self) -> Option<(String, &Value)> {
        match self {
            Node::Button { label, action, .. } => Some((label.clone(), action)),
            Node::Frame(f) if !f.action.is_null() => Some((if f.label.is_empty() { self.says() } else { f.label.clone() }, &f.action)),
            Node::Picture(p) if !p.action.is_null() => Some((p.called().into(), &p.action)),
            _ => None,
        }
    }

    /// The text in it as far as a name goes, or without any, its first icon.
    fn says(&self) -> String {
        let (mut out, mut icon) = (String::new(), "");
        self.walk(&mut |n| match n {
            // There can be thousands of texts in it.
            Node::Text(t) if out.len() < MAX_NAME => {
                let plain = t.plain();
                if !plain.is_empty() {
                    out.push_str(if out.is_empty() { "" } else { " " });
                    out.push_str(&plain);
                }
            }
            Node::Icon(i) if icon.is_empty() => icon = &i.name,
            _ => {}
        });
        if out.len() > MAX_NAME {
            out.truncate(out.floor_char_boundary(MAX_NAME));
            out.push('…');
        }
        if out.is_empty() { icon.to_string() } else { out }
    }

    /// Check limits and visit every button action.
    pub fn validate(&self, action_ok: &mut dyn FnMut(&Value) -> Result<(), String>) -> Result<(), TreeError> {
        let mut count = Count::default();
        self.check(1, &mut count, action_ok)
    }

    /// Something that is allowed, but that nobody means when they write it.
    pub fn slip(&self) -> Result<(), TreeError> {
        let mut blank = false;
        self.walk(&mut |n| blank |= matches!(n, Node::Canvas { shapes, action, background, .. } if shapes.is_empty() && action.is_null() && matches!(background.as_str(), "" | "clear")));
        if blank {
            return Err(TreeError("a canvas has nothing on it: draw something with `shapes`, or leave it out and say in a text that there's nothing yet".into()));
        }
        Ok(())
    }

    /// A component as it was understood before there were primitives. What it had
    /// besides that did nothing, so an app from then may still say anything there.
    /// Takes parts out of what it's given, because a copy for each level could be very large.
    pub fn as_before(mut v: Value) -> Value {
        let Some(o) = v.as_object_mut() else { return v };
        let has: &[&str] = match o.get("type").and_then(Value::as_str).unwrap_or("") {
            "text" => &["text", "tone", "mono"],
            "row" | "column" => &["children"],
            "input" => &["name", "label", "placeholder", "value"],
            "canvas" => &["width", "height", "background", "shapes", "action"],
            "card" => &["title", "children"],
            _ => return v,
        };
        let shape = ["rect", "circle", "line", "text", "at", "color", "radius", "width", "size", "center"];
        o.retain(|k, _| k == "type" || has.contains(&k.as_str()));
        if let Some(Value::Array(all)) = o.get_mut("children") {
            all.iter_mut().for_each(|c| *c = Node::as_before(core::mem::take(c)));
        }
        if let Some(Value::Array(all)) = o.get_mut("shapes") {
            all.iter_mut().filter_map(|s| s.as_object_mut()).for_each(|s| s.retain(|k, _| k == "type" || shape.contains(&k.as_str())));
        }
        v
    }

    /// Visit everything that can be pressed: its action, what its inputs would
    /// say, and for a canvas the place in its middle.
    pub fn actions(&self, visit: Press) {
        let mut form = fos_json::Map::new();
        self.walk(&mut |n| {
            if let Node::Input { name, value, .. } = n {
                form.insert(name.clone(), Value::String(if value.is_empty() { "5".into() } else { value.clone() }));
            }
        });
        self.walk(&mut |n| match n {
            Node::Canvas { action, width, height, .. } if !action.is_null() => {
                visit(action, Value::Null, Some(At::Canvas(width / 2, height / 2)))
            }
            Node::Map(m) => {
                let spot = m.says();
                if !m.action.is_null() {
                    visit(&m.action, Value::Null, Some(At::Map(spot.lat, spot.lon)));
                }
                m.presses().for_each(|(_, action)| visit(action, Value::Object(form.clone()), None));
            }
            n => {
                if let Some((_, action)) = n.press() {
                    visit(action, Value::Object(form.clone()), None)
                }
            }
        });
    }

    /// The width that suits a view built around a picture, such as a game, so
    /// that it can sit in the middle. `None` if there is no picture in it, or if
    /// boxes say what goes where.
    fn snug(&self) -> Option<i32> {
        let (mut picture, mut boxes) = (false, false);
        self.walk(&mut |n| {
            picture |= matches!(n, Node::Canvas { stretch: false, wide: false, .. });
            boxes |= matches!(n, Node::Frame(_));
        });
        (picture && !boxes).then(|| self.wants().max(400))
    }

    /// Whether a page made of this starts with its title, which brings its own room above it.
    pub fn is_titled(&self) -> bool {
        matches!(self, Node::Column { children } if matches!(children.first(), Some(Node::Heading { .. })))
    }

    /// The most room that a page made of this takes. One box can ask for more or less with `max`.
    pub fn page(&self) -> i32 {
        match self {
            Node::Frame(f) => match f.place.max {
                Some(Size::Px(n)) => n.clamp(270, WIDEST),
                _ => PAGE,
            },
            _ => self.snug().map_or(PAGE, |w| w.min(PAGE)),
        }
    }

    /// Whether a page made of this has something at its side, with room for that in this width. Then it takes all of the width.
    pub fn beside(&self, width: i32) -> bool {
        let children = match self {
            Node::Frame(f) if f.flow == crate::prim::Flow::Column && !f.is_grid() => &f.children,
            Node::Column { children } => children,
            _ => return false,
        };
        width >= BESIDE && matches!(children.first(), Some(Node::Frame(s)) if s.side)
    }

    fn wants(&self) -> i32 {
        match self {
            Node::Column { children } => children.iter().map(Node::wants).max().unwrap_or(0),
            Node::Card { children, .. } => children.iter().map(Node::wants).max().unwrap_or(0) + 32,
            Node::Row { children } => children.iter().map(|c| c.wants() + 12).sum(),
            Node::Canvas { width, .. } => *width,
            Node::Map(_) => PAGE,
            Node::Picture(_) => 320,
            // About as wide as its text, which is close enough here.
            Node::Button { label, .. } | Node::Badge { text: label, .. } => (label.chars().count() as i32 * 9 + 28).min(400),
            _ => 130,
        }
    }

    /// Whether it's drawn as a panel of its own.
    pub fn is_card(&self) -> bool {
        match self {
            Node::Card { .. } | Node::Stat { .. } | Node::Chart { .. } => true,
            // The small ones, such as a dot or a cell, would only flicker.
            Node::Frame(f) => !f.children.is_empty() && (!f.fill.0.is_empty() || !f.border.is_empty()),
            _ => false,
        }
    }

    pub fn walk<'a>(&'a self, visit: &mut dyn FnMut(&'a Node)) {
        visit(self);
        self.children().iter().for_each(|c| c.walk(visit));
    }

    /// Turn this into a picture of itself, with nothing to press or fill in.
    pub fn still(&mut self) {
        match self {
            Node::Column { children } | Node::Row { children } | Node::Card { children, .. } => children.iter_mut().for_each(Node::still),
            Node::Frame(f) => {
                f.action = Value::Null;
                f.children.iter_mut().for_each(Node::still)
            }
            Node::Button { label, .. } => *self = Node::Badge { text: core::mem::take(label), tone: Tone::Muted },
            Node::Input { label, value, .. } => {
                *self = Node::text(format!("{label} {value}"), Tone::Muted)
            }
            Node::Canvas { action, .. } => *action = Value::Null,
            Node::Map(m) => {
                (m.fixed, m.action) = (true, Value::Null);
                m.markers.iter_mut().for_each(|m| m.action = Value::Null);
            }
            Node::Picture(p) => p.action = Value::Null,
            // By name, so that a new component has to be thought about here.
            Node::Heading { .. } | Node::Text(_) | Node::Markdown { .. } | Node::Icon(_) | Node::Stat { .. } | Node::Badge { .. } | Node::Progress { .. } | Node::Chart { .. } => {}
            Node::List { .. } | Node::Divider | Node::Files | Node::Timers | Node::File { .. } => {}
        }
    }

    fn check(
        &self,
        depth: usize,
        count: &mut Count,
        action_ok: &mut dyn FnMut(&Value) -> Result<(), String>,
    ) -> Result<(), TreeError> {
        let err = |s: String| Err(TreeError(s));
        count.nodes += 1;
        if count.nodes > MAX_NODES {
            return err(format!("a page can show at most {MAX_NODES} components at once: show a part, with buttons for the rest"));
        }
        if depth > MAX_DEPTH {
            return err(format!("nested deeper than {MAX_DEPTH}"));
        }
        let text = core::cell::Cell::new(0);
        let add = |s: &String| text.set(text.get() + s.len());
        let color = |what: &str, c: &String| match c.is_empty() || Theme::DARK.color(c).is_some() {
            true => Ok(()),
            false => Err(TreeError(format!("{what}: there is no colour \"{c}\". Use a tone, a common name or #rrggbb, with /20 behind it for 20% of it"))),
        };
        match self {
            Node::Column { children } | Node::Row { children } | Node::Card { children, .. } => {
                for c in children {
                    c.check(depth + 1, count, action_ok)?;
                }
                if let Node::Card { title, .. } = self {
                    add(title);
                }
            }
            Node::Frame(f) => {
                unknown("a box", &f.rest, Frame::HAS).map_err(TreeError)?;
                let mut scrolls = 0;
                // What is at the side of a page scrolls too.
                if f.scroll.is_some() || f.side {
                    self.walk(&mut |n| scrolls += matches!(n, Node::Frame(f) if f.scroll.is_some() || f.side) as usize);
                }
                if scrolls > 1 {
                    return err("a box with `scroll` or `side` can't be inside another one: leave it out of one of them".into());
                }
                f.fill.0.iter().chain([&f.border, &f.color]).try_for_each(|c| color("a box", c))?;
                if !f.action.is_null() {
                    let name = self.press().map_or(String::new(), |p| p.0);
                    if name.is_empty() {
                        return err("a box with an `action` needs text in it, or a `label` that says what it does".into());
                    }
                    action_ok(&f.action).map_err(|e| TreeError(format!("box \"{name}\": {e}")))?;
                }
                for c in &f.children {
                    c.check(depth + 1, count, action_ok)?;
                }
                add(&f.label);
            }
            Node::Text(t) => {
                unknown("text", &t.rest, Text::HAS).map_err(TreeError)?;
                color("text", &t.color)?;
                t.spans.iter().try_for_each(|s| color("text", &s.color))?;
                count.nodes += t.spans.len();
                add(&t.text);
                t.spans.iter().for_each(|s| add(&s.text));
            }
            Node::Icon(i) => {
                unknown("an icon", &i.rest, Icon::HAS).map_err(TreeError)?;
                color("an icon", &i.color)?;
                if !icon_names().any(|n| n == i.name) {
                    return err(format!("there is no icon \"{}\", only: {}", i.name, icon_names().collect::<Vec<_>>().join(" ")));
                }
            }
            Node::Markdown { text, mark } => {
                count.nodes += text.lines().count();
                [text, mark].into_iter().for_each(add);
            }
            Node::Heading { text } | Node::Badge { text, .. } => add(text),
            Node::Stat { label, value, detail, .. } => [label, value, detail].into_iter().for_each(add),
            Node::Progress { label, .. } => add(label),
            Node::Chart { label, points } => {
                if points.len() > 60 {
                    return err("chart has more than 60 points".into());
                }
                add(label);
                points.iter().for_each(|p| add(&p.label));
            }
            Node::List { items } => {
                count.nodes += items.len();
                items.iter().flat_map(|i| [&i.title, &i.detail, &i.badge]).for_each(add);
            }
            Node::Input { name, label, placeholder, value, rest, .. } => {
                unknown("an input", rest, "name, label, placeholder, value, lines, send, focus").map_err(TreeError)?;
                if name.is_empty() || name.len() > 40 {
                    return err("input needs a name of 1 to 40 characters".into());
                }
                [label, placeholder, value].into_iter().for_each(add);
            }
            Node::Button { label, action, .. } => {
                action_ok(action).map_err(|e| TreeError(format!("button \"{label}\": {e}")))?;
                add(label);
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
                if shapes.iter().filter_map(|s| s.path.as_ref()).map(Vec::len).sum::<usize>() > MAX_SHAPES {
                    return err(format!("the paths of a canvas can have at most {MAX_SHAPES} points"));
                }
                count.points += shapes.iter().map(Shape::points).sum::<usize>();
                shapes.iter().filter_map(|s| s.text.as_ref()).for_each(add);
            }
            Node::Map(m) => {
                m.check(&|what, c| color(what, c).map_err(|e| e.0), action_ok).map_err(TreeError)?;
                count.nodes += m.markers.len();
                count.points += m.count();
                if count.maps.iter().any(|n| n == m.id()) {
                    return err(format!("two maps are called \"{}\": give each a `name` of its own", m.id()));
                }
                count.maps.push(m.id().into());
                if count.maps.len() > MAX_MAPS {
                    return err(format!("a view can have at most {MAX_MAPS} maps"));
                }
                m.markers.iter().for_each(|m| add(&m.label));
            }
            Node::Picture(p) => {
                unknown("a picture", &p.rest, Picture::HAS).map_err(TreeError)?;
                p.check().map_err(TreeError)?;
                if !p.action.is_null() {
                    if p.label.is_empty() {
                        return err("a picture with an `action` needs a `label` that says what is in it".into());
                    }
                    action_ok(&p.action).map_err(|e| TreeError(format!("picture \"{}\": {e}", p.label)))?;
                }
                [&p.src, &p.label].into_iter().for_each(add);
            }
            Node::File { path } => add(path),
            Node::Divider | Node::Files | Node::Timers => {}
        }
        count.text += text.get();
        if count.text > MAX_TEXT {
            return err(format!("a page can show at most {} KB of text at once: show a part, with buttons for the rest", MAX_TEXT >> 10));
        }
        if count.points > MAX_POINTS {
            return err(format!("the paths and arcs of a view can have at most {MAX_POINTS} points together. An arc or a circle on a map has up to 181, and a smooth path 8 for each of its own"));
        }
        if count.nodes > MAX_NODES {
            return err(format!("a page can show at most {MAX_NODES} things at once: show a part, with buttons for the rest"));
        }
        Ok(())
    }
}
