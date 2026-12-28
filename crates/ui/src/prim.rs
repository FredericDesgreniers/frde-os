//! The primitives that everything on a screen is made of: a box, text, an icon,
//! a picture and an input. What they can say about place, size and look is here.
//!
//! All of it is written by a model, so a number is held to what a screen can use,
//! and a name that doesn't exist is an error that says which ones do.
use crate::Node;
use alloc::{collections::BTreeMap, format, string::String, string::ToString, vec, vec::Vec};
use fos_json::{json, Error, FromJson, Sink, Source, ToJson, Value};

/// The largest size, gap or place, in pixels.
const MOST: i64 = 4000;
/// The most rows or columns a grid can have.
pub const MAX_TRACKS: i32 = 400;

fn whole(v: &Value) -> Option<i32> {
    // Not `round`, which has no place without an operating system.
    let n = v.as_f64()?.clamp(-MOST as f64, MOST as f64);
    Some(if n < 0.0 { n - 0.5 } else { n + 0.5 } as i32)
}
fn length(v: &Value) -> Option<i32> {
    whole(v).filter(|n| *n >= 0)
}

/// Read by hand, so that a mistake is explained in the words of this syntax.
macro_rules! written {
    ($name:ty, $read:expr, $write:expr, $form:expr) => {
        impl FromJson for $name {
            fn read<S: Source>(from: S) -> fos_json::Result<Self> {
                let v = from.value()?;
                #[allow(clippy::redundant_closure_call, reason = "that is how the macro takes it")]
                ($read)(&v).ok_or_else(|| Error::new(format!("{v} isn't {}", $form)))
            }
        }
        impl ToJson for $name {
            fn write<S: Sink>(&self, to: S) -> S::Done {
                #[allow(clippy::redundant_closure_call, reason = "that is how the macro takes it")]
                let v: Value = ($write)(self);
                v.write(to)
            }
        }
    };
}

/// How wide or high something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Px(i32),
    /// Of what is around it, in hundredths of a percent.
    Part(i32),
    /// A share of the space that is left.
    Fill(i32),
    /// As much as its content needs.
    Fit,
}
impl Size {
    fn read(v: &Value) -> Option<Size> {
        let Some(s) = v.as_str() else { return length(v).map(Size::Px) };
        let number = |s: &str| s.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
        match s {
            "fill" => Some(Size::Fill(1)),
            "fit" | "auto" => Some(Size::Fit),
            _ => {
                if let Some(n) = s.strip_suffix('%') {
                    number(n).map(|n| Size::Part((n.min(100.0) * 100.0) as i32))
                } else if let Some(n) = s.strip_suffix("fr") {
                    number(n).map(|n| Size::Fill((n as i32).clamp(1, 100)))
                } else {
                    number(s.strip_suffix("px").unwrap_or(s)).map(|n| Size::Px(n.min(MOST as f64) as i32))
                }
            }
        }
    }
    fn write(&self) -> Value {
        match self {
            Size::Px(n) => json!(n),
            Size::Part(n) => json!(format!("{}%", *n as f64 / 100.0)),
            Size::Fill(1) => json!("fill"),
            Size::Fill(n) => json!(format!("{n}fr")),
            Size::Fit => json!("fit"),
        }
    }
}
written!(Size, Size::read, Size::write, "a size: use a number of pixels, \"50%\", \"fill\", \"2fr\" or \"fit\"");

/// Where something is in the space that it gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pos {
    Px(i32),
    Part(i32),
    Start,
    Center,
    End,
    Stretch,
}
impl Pos {
    fn read(v: &Value) -> Option<Pos> {
        Some(match v.as_str() {
            Some("start" | "left" | "top") => Pos::Start,
            Some("center" | "middle") => Pos::Center,
            Some("end" | "right" | "bottom") => Pos::End,
            Some("stretch" | "fill") => Pos::Stretch,
            _ => match Size::read(v)? {
                Size::Px(n) => Pos::Px(n),
                Size::Part(n) => Pos::Part(n),
                _ => return None,
            },
        })
    }
    fn write(&self) -> Value {
        match self {
            Pos::Px(n) => json!(n),
            Pos::Part(n) => Size::Part(*n).write(),
            Pos::Start => json!("start"),
            Pos::Center => json!("center"),
            Pos::End => json!("end"),
            Pos::Stretch => json!("stretch"),
        }
    }
}
written!(Pos, Pos::read, Pos::write, "a place: use pixels, \"50%\", \"start\", \"center\", \"end\" or \"stretch\"");

/// Which row or column of a grid, from 1, and how many of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell(pub i32, pub i32);
impl Cell {
    fn read(v: &Value) -> Option<Cell> {
        let n = |v: &Value| whole(v).map(|n| n.clamp(1, MAX_TRACKS));
        match v {
            Value::Array(a) => match &a[..] {
                [at] => n(at).map(|at| Cell(at, 1)),
                [at, span] => Some(Cell(n(at)?, n(span)?)),
                _ => None,
            },
            v => n(v).map(|at| Cell(at, 1)),
        }
    }
    fn write(&self) -> Value {
        if self.1 == 1 { json!(self.0) } else { json!([self.0, self.1]) }
    }
}
written!(Cell, Cell::read, Cell::write, "a cell: use its number from 1, or [number, how many it covers]");

/// The columns or rows of a grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tracks {
    Each(Vec<Size>),
    /// So many of the same size.
    Same(i32, Size),
    /// As many as fit, when each is at least this wide.
    Min(i32),
}
impl Tracks {
    fn read(v: &Value) -> Option<Tracks> {
        match v {
            Value::Array(a) => {
                let mut all = vec![];
                for v in a {
                    match Size::read(v) {
                        Some(size) => all.push(size),
                        // Some of the same among others, as in [32, {"count": 24, "size": 40}].
                        None => match Tracks::read(v).filter(|_| v.is_object())? {
                            Tracks::Same(n, size) => all.extend(vec![size; n as usize]),
                            _ => return None,
                        },
                    }
                }
                (!all.is_empty() && all.len() <= MAX_TRACKS as usize).then_some(Tracks::Each(all))
            }
            Value::Object(o) => match (o.get("min"), o.get("count"), o.get("size")) {
                (Some(min), None, None) => length(min).map(|n| Tracks::Min(n.max(1))),
                (None, Some(n), size) => Some(Tracks::Same(whole(n)?.clamp(1, MAX_TRACKS), size.map_or(Some(Size::Fill(1)), Size::read)?)),
                _ => None,
            },
            Value::Number(_) => whole(v).map(|n| Tracks::Same(n.clamp(1, MAX_TRACKS), Size::Fill(1))),
            _ => None,
        }
    }
    fn write(&self) -> Value {
        match self {
            Tracks::Each(all) => json!(all),
            Tracks::Same(n, Size::Fill(1)) => json!(n),
            Tracks::Same(n, size) => json!({"count": n, "size": size}),
            Tracks::Min(n) => json!({"min": n}),
        }
    }
}
written!(Tracks, Tracks::read, Tracks::write, "right for columns or rows: use a number, sizes such as [80, \"fill\", \"fit\"], {\"count\": 24, \"size\": 40} or {\"min\": 240}");

/// Between things: down, then across.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gap(pub i32, pub i32);
impl Gap {
    fn read(v: &Value) -> Option<Gap> {
        match v {
            Value::Array(a) => match &a[..] {
                [down, across] => Some(Gap(length(down)?, length(across)?)),
                _ => None,
            },
            v => length(v).map(|n| Gap(n, n)),
        }
    }
    fn write(&self) -> Value {
        if self.0 == self.1 { json!(self.0) } else { json!([self.0, self.1]) }
    }
}
written!(Gap, Gap::read, Gap::write, "a gap: use pixels, or [between rows, between columns]");

/// Inside the edges: top, right, bottom, left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad(pub [i32; 4]);
impl Pad {
    fn read(v: &Value) -> Option<Pad> {
        match v {
            Value::Array(a) => match &a.iter().map(length).collect::<Option<Vec<_>>>()?[..] {
                [v, h] => Some(Pad([*v, *h, *v, *h])),
                [t, r, b, l] => Some(Pad([*t, *r, *b, *l])),
                _ => None,
            },
            v => length(v).map(|n| Pad([n; 4])),
        }
    }
    fn write(&self) -> Value {
        let [t, r, b, l] = self.0;
        if t == r && t == b && t == l { json!(t) } else { json!([t, r, b, l]) }
    }
}
written!(Pad, Pad::read, Pad::write, "a pad: use pixels, [above and below, beside] or [top, right, bottom, left]");

/// One colour, or two that flow into each other from top to bottom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fill(pub Vec<String>);
impl Fill {
    fn read(v: &Value) -> Option<Fill> {
        match v {
            Value::String(s) if s.is_empty() => Some(Fill::default()),
            Value::String(s) => Some(Fill(vec![s.clone()])),
            Value::Array(a) if a.len() >= 2 => [&a[0], &a[a.len() - 1]].iter().map(|c| c.as_str().map(String::from)).collect::<Option<_>>().map(Fill),
            _ => None,
        }
    }
    fn write(&self) -> Value {
        match &self.0[..] {
            [] => json!(""),
            [one] => json!(one),
            both => json!(both),
        }
    }
}
written!(Fill, Fill::read, Fill::write, "a fill: use a colour, or a list of two for a gradient");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Flow {
    #[default]
    Column,
    Row,
    /// A row of which nothing is made narrower: what does not fit goes to the next line.
    Wrap,
    Grid,
    /// All in the same place, later ones on top.
    Layers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Align {
    #[json(alias = "left", alias = "top")]
    Start,
    #[json(alias = "middle")]
    Center,
    #[json(alias = "right", alias = "bottom")]
    End,
    Stretch,
    /// Texts of different sizes on one line.
    Baseline,
    /// The first at the start, the last at the end.
    #[json(alias = "space-between")]
    Between,
}

/// What any primitive can say about where it is in the box around it.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct Place {
    #[json(skip_serializing_if = "Option::is_none")]
    pub width: Option<Size>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub height: Option<Size>,
    /// The narrowest and the widest it can be, in pixels.
    #[json(skip_serializing_if = "Option::is_none")]
    pub min: Option<Size>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub max: Option<Size>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub x: Option<Pos>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub y: Option<Pos>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub col: Option<Cell>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub row: Option<Cell>,
}

/// Properties that don't exist, kept only until `check` has complained about them.
pub type Rest = BTreeMap<String, Value>;

/// The one container. It puts what is in it below, beside, between or on top of
/// each other, can be coloured in, and can be pressed.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct Frame {
    #[json(skip_serializing_if = "is_default")]
    pub flow: Flow,
    #[json(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Tracks>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub rows: Option<Tracks>,
    #[json(skip_serializing_if = "is_default")]
    pub gap: Gap,
    #[json(skip_serializing_if = "is_default")]
    pub pad: Pad,
    #[json(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[json(skip_serializing_if = "Option::is_none")]
    pub justify: Option<Align>,
    #[json(skip_serializing_if = "is_default")]
    pub fill: Fill,
    #[json(skip_serializing_if = "is_default")]
    pub border: String,
    #[json(skip_serializing_if = "is_default")]
    pub radius: i32,
    /// Of the text and icons in it that don't say their own.
    #[json(skip_serializing_if = "is_default")]
    pub color: String,
    /// It scrolls when there isn't enough room: sideways if it would get narrower than
    /// this inside, and down if it has a `height` in pixels and more is in it.
    #[json(skip_serializing_if = "Option::is_none", deserialize_with = "scroll")]
    pub scroll: Option<i32>,
    /// What the page is about, for one that is read from its end, such as a conversation. It
    /// begins at its end, and stays there while it grows. Only for the box around everything.
    #[json(skip_serializing_if = "is_default")]
    pub follow: String,
    /// It stays in sight at the bottom while the page scrolls behind it, such as what someone
    /// writes in. Only for the last one in the box around everything.
    #[json(skip_serializing_if = "is_default")]
    pub foot: bool,
    /// It stays in sight at the left while the page scrolls beside it, such as a list of what there is
    /// to go to, and scrolls by itself. Without room for both, it isn't there. Only for the first one in the box around everything.
    #[json(skip_serializing_if = "is_default")]
    pub side: bool,
    /// Width to height.
    #[json(skip_serializing_if = "Option::is_none")]
    pub ratio: Option<[i32; 2]>,
    /// A harness command, for something that can be pressed.
    #[json(skip_serializing_if = "Value::is_null")]
    pub action: Value,
    /// What pressing it is called, if its text doesn't say.
    #[json(skip_serializing_if = "is_default")]
    pub label: String,
    #[json(flatten)]
    pub place: Place,
    pub children: Vec<Node>,
    #[json(flatten, skip_serializing)]
    pub rest: Rest,
}

/// A part of a text that looks different.
#[derive(Clone, Debug, Default, PartialEq, ToJson)]
pub struct Span {
    pub text: String,
    #[json(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[json(skip_serializing_if = "is_default")]
    pub mono: bool,
    #[json(skip_serializing_if = "is_default")]
    pub color: String,
    /// Someone looks for this. Only the layout knows it.
    #[json(skip)]
    pub sought: bool,
}
impl FromJson for Span {
    fn read<S: Source>(from: S) -> fos_json::Result<Self> {
        let v = from.value()?;
        let word = |k: &str| v[k].as_str().unwrap_or("").to_string();
        match (&v, &v["text"]) {
            (Value::String(s), _) => Ok(Span { text: s.clone(), ..Default::default() }),
            (_, Value::String(text)) => Ok(Span { text: text.clone(), bold: v["bold"].as_bool(), mono: v["mono"] == true, color: word("color"), sought: false }),
            _ => Err(Error::new(format!("{v} isn't a span: use a text, or {{\"text\": \"…\", \"bold\": true, \"color\": \"accent\"}}"))),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct Text {
    pub text: String,
    /// In place of `text`, when parts of it look different.
    #[json(skip_serializing_if = "is_default")]
    pub spans: Vec<Span>,
    /// In pixels. The nearest of `SIZES` is used, and 0 is that of normal text.
    #[json(skip_serializing_if = "is_default")]
    pub size: i32,
    /// Large text is bold if this isn't given.
    #[json(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[json(skip_serializing_if = "is_default")]
    pub mono: bool,
    #[json(skip_serializing_if = "is_default")]
    pub strike: bool,
    /// What `color` was called before there were other colours than tones.
    #[json(skip_serializing_if = "is_default")]
    pub tone: crate::Tone,
    #[json(skip_serializing_if = "is_default")]
    pub color: String,
    #[json(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// The most lines. What doesn't fit ends in an ellipsis. 0 is no limit.
    #[json(skip_serializing_if = "is_default")]
    pub lines: i32,
    #[json(flatten)]
    pub place: Place,
    #[json(flatten, skip_serializing)]
    pub rest: Rest,
}

#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct Icon {
    pub name: String,
    /// It turns, for something that goes on right now.
    #[json(skip_serializing_if = "is_default")]
    pub spin: bool,
    #[json(skip_serializing_if = "is_default")]
    pub size: i32,
    #[json(skip_serializing_if = "is_default")]
    pub color: String,
    #[json(flatten)]
    pub place: Place,
    #[json(flatten, skip_serializing)]
    pub rest: Rest,
}

/// The width to keep. `true` is that of what is in it.
fn scroll(from: impl Source) -> fos_json::Result<Option<i32>> {
    match from.value()? {
        Value::Null | Value::Bool(false) => Ok(None),
        Value::Bool(true) => Ok(Some(0)),
        v => match v.as_f64() {
            Some(n) => Ok(Some((n as i32).clamp(0, 4000))),
            None => Err(Error::new(format!("{v} isn't a scroll: use the least width in pixels that it needs inside, or true"))),
        },
    }
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Few sizes, so that they go together and the glyph cache stays small.
pub const SIZES: [u8; 11] = [11, 13, 15, 18, 20, 24, 28, 34, 40, 52, 64];

const PLACE: &str = "width, height, min, max, x, y, col, row";

/// Say what is wrong with a name that isn't one, in a way that can be acted on.
pub(crate) fn unknown(what: &str, rest: &Rest, has: &str) -> Result<(), String> {
    let Some(name) = rest.keys().next() else { return Ok(()) };
    let hint = match name.as_str() {
        n if n.starts_with("margin") => " Use `gap` and `pad` of the box around it.",
        "background" => " Use `fill`.",
        "padding" => " Use `pad`.",
        "tone" => " Use `color`.",
        "alignSelf" => " Use `x` or `y`.",
        "overflow" => " Use `scroll`.",
        "shadow" | "opacity" | "style" | "class" => " There is no such thing here.",
        "children" => " Put it in a box.",
        _ => "",
    };
    Err(format!("{what} has no `{name}`.{hint} It has {has}, and as anything in a box {PLACE}"))
}

impl Frame {
    pub(crate) const HAS: &str = "flow, columns, rows, gap, pad, align, justify, fill, border, radius, color, ratio, scroll, follow, foot, side, action, label, children";
    pub fn is_grid(&self) -> bool {
        self.flow == Flow::Grid || self.columns.is_some() || self.rows.is_some()
    }
}
impl Text {
    pub(crate) const HAS: &str = "text, spans, size, bold, mono, strike, color, align, lines";
    /// All of it, without how it looks.
    pub fn plain(&self) -> String {
        if self.spans.is_empty() { self.text.clone() } else { self.spans.iter().map(|s| s.text.as_str()).collect() }
    }
}
impl Icon {
    pub(crate) const HAS: &str = "name, size, color, spin";
}
