//! The components that have a name of their own, each written in the primitives.
//! Nothing here can do what a model couldn't write itself.
use crate::{
    arrange::{Item, Kind},
    layout::{clock, Ctx, GAP},
    prim::{Align, Fill, Flow, Frame, Gap, Pad, Place, Pos, Size, Text, Tracks},
    Node, Tone,
};
use alloc::{borrow::Cow, format, string::{String, ToString}, vec, vec::Vec};
use serde_json::Value;

const MIN_BUTTON: i32 = 44;

fn frame<'a>(f: Frame, kids: Vec<Item<'a>>) -> Item<'a> {
    let place = f.place.clone();
    Item::new(Kind::Frame(Cow::Owned(f), kids), place)
}
fn stack<'a>(gap: i32, kids: Vec<Item<'a>>) -> Item<'a> {
    frame(Frame { gap: Gap(gap, gap), ..Default::default() }, kids)
}
fn words<'a>(text: impl Into<String>, size: i32, tone: Tone) -> Item<'a> {
    let t = Text { text: text.into(), size, tone, ..Default::default() };
    Item::new(Kind::Text(Cow::Owned(t)), Place::default())
}
fn strong<'a>(text: impl Into<String>) -> Item<'a> {
    let t = Text { text: text.into(), bold: Some(true), ..Default::default() };
    Item::new(Kind::Text(Cow::Owned(t)), Place::default())
}
/// One line, which can get shorter if there is no room.
fn short<'a>(text: impl Into<String>, tone: Tone) -> Item<'a> {
    let t = Text { text: text.into(), size: 13, tone, lines: 1, ..Default::default() };
    Item::new(Kind::Text(Cow::Owned(t)), Place::default())
}
fn wide(mut i: Item<'_>) -> Item<'_> {
    i.place.width = Some(Size::Fill(1));
    i
}
fn panel(kids: Vec<Item<'_>>, gap: i32) -> Item<'_> {
    let look = Frame { fill: Fill(vec!["card".into()]), border: "edge".into(), radius: 16, pad: Pad([16; 4]), gap: Gap(gap, gap), ..Default::default() };
    Item { card: true, ..frame(look, kids) }
}
fn line<'a>() -> Item<'a> {
    let place = Place { height: Some(Size::Px(1)), width: Some(Size::Fill(1)), ..Default::default() };
    frame(Frame { fill: Fill(vec!["edge".into()]), place, ..Default::default() }, vec![])
}

fn bar<'a>(part: i64, whole: i64, height: i32) -> Item<'a> {
    let whole = whole.max(1);
    // Values come from a model, so they can be as large as i64 allows.
    let done = (part.clamp(0, whole) as i128 * 10_000 / whole as i128) as i32;
    let color = |name: &str, width| Frame {
        fill: Fill(vec![name.into()]),
        radius: height / 2,
        place: Place { width: Some(width), height: Some(Size::Px(height)), ..Default::default() },
        ..Default::default()
    };
    let filled = if done > 0 { vec![frame(color("accent", Size::Part(done)), vec![])] } else { vec![] };
    frame(color("control", Size::Fill(1)), filled)
}

fn row<'a>(align: Align, kids: Vec<Item<'a>>) -> Item<'a> {
    frame(Frame { flow: Flow::Row, gap: Gap(GAP, GAP), align: Some(align), ..Default::default() }, kids)
}

/// A title with something under it and something at the side, and lines in between.
fn rows<'a>(all: Vec<(String, String, String, Tone)>, empty: &str) -> Item<'a> {
    if all.is_empty() {
        return words(empty, 0, Tone::Muted);
    }
    let mut kids = vec![];
    for (title, detail, side, tone) in all {
        if !kids.is_empty() {
            kids.push(line());
        }
        let mut left = vec![words(title, 0, Tone::Normal)];
        if !detail.is_empty() {
            left.push(words(detail, 13, Tone::Muted));
        }
        let mut both = vec![wide(stack(0, left))];
        if !side.is_empty() {
            both.push(short(side, if tone == Tone::Normal { Tone::Muted } else { tone }));
        }
        kids.push(row(Align::Start, both));
    }
    stack(7, kids)
}

impl<'a> Ctx<'a> {
    pub(crate) fn item(&self, n: &'a Node) -> Item<'a> {
        let all = |children: &'a [Node]| -> Vec<Item<'a>> { children.iter().map(|c| self.item(c)).collect() };
        match n {
            Node::Frame(f) => Item { card: n.is_card(), ..Item::new(Kind::Frame(Cow::Borrowed(f), all(&f.children)), f.place.clone()) },
            Node::Text(t) => Item::new(Kind::Text(Cow::Borrowed(t)), t.place.clone()),
            Node::Icon(i) => Item::new(Kind::Icon(i), i.place.clone()),
            Node::Input { place, .. } => Item::new(Kind::Input(n), (**place).clone()),
            Node::Canvas { .. } => Item::new(Kind::Canvas(n), Place::default()),

            Node::Column { children } => stack(GAP, all(children)),
            Node::Row { children } => {
                let kids = children.iter().map(|c| {
                    let mut i = self.item(c);
                    // Panels side by side get equal heights.
                    i.place.y = Some(if c.is_card() { Pos::Stretch } else { Pos::Start });
                    if !matches!(c, Node::Button { .. } | Node::Badge { .. }) && i.place.width.is_none() {
                        (i.place.width, i.place.min) = (Some(Size::Fill(1)), Some(Size::Px(120)));
                    }
                    i
                });
                row(Align::Start, kids.collect())
            }
            Node::Card { title, children } => {
                let title = (!title.is_empty()).then(|| strong(title));
                panel(title.into_iter().chain(all(children)).collect(), GAP)
            }
            Node::Heading { text } => words(text, 20, Tone::Normal),
            Node::Stat { label, value, detail, tone } => {
                let mut kids = vec![words(label, 13, Tone::Muted), words(value, 28, *tone)];
                if !detail.is_empty() {
                    kids.push(words(detail, 13, Tone::Muted));
                }
                panel(kids, 0)
            }
            Node::Badge { text, tone } => {
                let place = Place { width: Some(Size::Fit), ..Default::default() };
                let look = Frame { fill: Fill(vec!["control".into()]), radius: 12, pad: Pad([3, 8, 3, 8]), place, ..Default::default() };
                frame(look, vec![short(text, *tone)])
            }
            Node::Progress { label, value } => {
                let value = (*value).clamp(0, 100);
                let top = row(Align::Start, vec![wide(words(label, 0, Tone::Normal)), short(format!("{value}%"), Tone::Muted)]);
                stack(4, vec![top, bar(value, 100, 8)])
            }
            Node::Chart { label, points } => {
                let most = points.iter().map(|p| p.value).max().unwrap_or(0);
                let cells = points.iter().flat_map(|p| {
                    let mut name = short(&p.label, Tone::Muted);
                    name.place.max = Some(Size::Px(140));
                    [name, bar(p.value, most, 12), short(p.value.to_string(), Tone::Normal)]
                });
                let columns = Some(Tracks::Each(vec![Size::Fit, Size::Fill(1), Size::Fit]));
                let grid = Frame { columns, gap: Gap(6, GAP), align: Some(Align::Center), ..Default::default() };
                panel(vec![strong(label), frame(grid, cells.collect())], 8)
            }
            Node::List { items } => rows(items.iter().map(|i| (i.title.clone(), i.detail.clone(), i.badge.clone(), i.tone)).collect(), "Nothing here yet."),
            Node::Divider => line(),
            Node::Button { label, primary, action } => {
                let look = Frame {
                    fill: Fill(vec![if *primary { "accent" } else { "control" }.into()]),
                    border: if *primary { "" } else { "edge" }.into(),
                    radius: 11,
                    pad: Pad([8, 14, 8, 14]),
                    // Always something that can be pressed, even without a command.
                    action: if action.is_null() { Value::Bool(false) } else { action.clone() },
                    // So that buttons with a letter or nothing on them still line up, as on a board.
                    place: Place { width: Some(Size::Fit), min: Some(Size::Px(MIN_BUTTON)), ..Default::default() },
                    ..Default::default()
                };
                let text = Text { text: label.clone(), bold: Some(true), lines: 1, align: Some(Align::Center), ..Default::default() };
                frame(look, vec![Item::new(Kind::Text(Cow::Owned(text)), Place::default())])
            }
            Node::Files => {
                let files = self.data.files().into_iter();
                rows(files.map(|f| (f.path, String::new(), format!("{} B", f.bytes), Tone::Normal)).collect(), "No files yet.")
            }
            Node::Timers => {
                let timers = self.data.timers().into_iter();
                rows(timers.map(|t| (t.label, String::new(), clock(t.secs_left), Tone::Accent)).collect(), "No timers running.")
            }
            Node::File { path } => match self.data.file(path) {
                Some(text) => words(text, 0, Tone::Normal),
                None => words(format!("{path} doesn't exist yet."), 0, Tone::Muted),
            },
        }
    }
}
