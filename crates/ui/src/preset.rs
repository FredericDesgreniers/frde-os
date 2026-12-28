//! The components that have a name of their own, each written in the primitives.
//! Nothing here can do what a model couldn't write itself.
use crate::{
    arrange::{Item, Kind},
    layout::{clock, Ctx, CONTROL, CONTROL_RADIUS, GAP},
    prim::{Align, Fill, Flow, Frame, Gap, Pad, Place, Pos, Size, Text, Tracks},
    Node, Style, Tone,
};
use alloc::{borrow::Cow, format, string::{String, ToString}, vec, vec::Vec};
use fos_json::Value;

const MIN_BUTTON: i32 = 44;
/// Between the cards of a page, and above what begins a new part of it.
const BETWEEN: i32 = 16;
const PART: i32 = 32;
/// Above the words on a button.
const ABOVE: i32 = 9;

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
    let t = Text { text: text.into(), size: 18, bold: Some(true), ..Default::default() };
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
/// Whether there is so much room that cards can have more air in them.
pub fn roomy(width: i32) -> bool {
    width >= 560
}
/// What a card looks like, for one that isn't laid out like the others.
pub fn card(roomy: bool) -> Frame {
    Frame { fill: Fill(vec!["card".into()]), border: "edge".into(), radius: 16, pad: Pad([if roomy { 20 } else { 16 }; 4]), ..Default::default() }
}
fn panel(kids: Vec<Item<'_>>, gap: i32, roomy: bool) -> Item<'_> {
    Item { card: true, ..frame(Frame { gap: Gap(gap, gap), ..card(roomy) }, kids) }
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
    // Cards stand further apart than what is in them.
    let gap = if kids.iter().any(|k| k.card) { BETWEEN } else { GAP };
    frame(Frame { flow: Flow::Row, gap: Gap(gap, gap), align: Some(align), ..Default::default() }, kids)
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
        kids.push(row(Align::Baseline, both));
    }
    stack(10, kids)
}

/// How much a file holds, as people say it.
pub fn amount(bytes: usize) -> String {
    match bytes {
        1 => "1 byte".into(),
        0 | 2..1000 => format!("{bytes} bytes"),
        1000..1_000_000 => format!("{}.{} KB", bytes / 1000, bytes / 100 % 10),
        _ => format!("{}.{} MB", bytes / 1_000_000, bytes / 100_000 % 10),
    }
}

/// The name of a tone, as a colour.
fn named(tone: Tone) -> &'static str {
    match tone {
        Tone::Normal => "text",
        Tone::Muted => "muted",
        Tone::Accent => "accent",
        Tone::Good => "good",
        Tone::Warn => "warn",
        Tone::Bad => "bad",
    }
}

/// What a row takes, apart from its words.
const ROW: usize = 200;

impl<'a> Ctx<'a> {
    /// Show live data if there is room left on the page, and take that room. What
    /// comes first is always shown, so this is about showing much of it again and again.
    fn live<T>(&self, get: impl FnOnce() -> T, size: impl FnOnce(&T) -> usize, show: impl FnOnce(T) -> Item<'a>) -> Item<'a> {
        if self.live.get() == 0 {
            return words("There's too much on this page to show this as well.", 0, Tone::Muted);
        }
        let data = get();
        self.live.set(self.live.get().saturating_sub(size(&data)));
        show(data)
    }

    /// A whole page. What it starts with is its title.
    pub(crate) fn page(&self, n: &'a Node) -> Item<'a> {
        let Node::Column { children } = n else { return self.item(n) };
        let [Node::Heading { text }, rest @ ..] = &children[..] else { return self.item(n) };
        let mut top = vec![words(text, if self.roomy { 34 } else { 28 }, Tone::Normal)];
        // A line that says more about it belongs to it.
        let rest = match rest {
            [Node::Text(t), rest @ ..] if t.size == 0 => {
                top.push(self.item(&children[1]));
                rest
            }
            _ => rest,
        };
        let mut parts = vec![frame(Frame { pad: Pad([8, 0, 4, 0]), gap: Gap(4, 4), ..Default::default() }, top)];
        let mut rest = rest.iter().peekable();
        while let Some(c) = rest.next() {
            // A heading stands closer to what it's about than to what is above it.
            let next = if matches!(c, Node::Heading { .. }) { rest.next_if(|n| !matches!(n, Node::Heading { .. })) } else { None };
            parts.push(match next {
                Some(n) => stack(GAP, vec![self.item(c), self.item(n)]),
                None => self.item(c),
            });
        }
        stack(BETWEEN, parts)
    }

    pub(crate) fn item(&self, n: &'a Node) -> Item<'a> {
        let all = |children: &'a [Node]| -> Vec<Item<'a>> { children.iter().map(|c| self.item(c)).collect() };
        match n {
            Node::Frame(f) => Item { card: n.is_card(), ..Item::new(Kind::Frame(Cow::Borrowed(f), all(&f.children)), f.place.clone()) },
            Node::Text(t) => Item::new(Kind::Text(Cow::Borrowed(t)), t.place.clone()),
            Node::Icon(i) => Item::new(Kind::Icon(i), i.place.clone()),
            Node::Input { place, .. } => Item::new(Kind::Input(n), (**place).clone()),
            Node::Canvas { .. } => Item::new(Kind::Canvas(n), Place::default()),
            Node::Map(m) => Item::new(Kind::Map(m), m.place.clone()),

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
                panel(title.into_iter().chain(all(children)).collect(), GAP, self.roomy)
            }
            Node::Heading { text } => {
                let title = Frame { pad: Pad([PART - BETWEEN, 0, 0, 0]), ..Default::default() };
                frame(title, vec![words(text, 20, Tone::Normal)])
            }
            Node::Stat { label, value, detail, tone } => {
                let mut kids = vec![words(label, 13, Tone::Muted), words(value, 28, *tone)];
                if !detail.is_empty() {
                    kids.push(words(detail, 13, Tone::Muted));
                }
                panel(kids, 2, self.roomy)
            }
            Node::Badge { text, tone } => {
                let place = Place { width: Some(Size::Fit), ..Default::default() };
                let fill = match tone {
                    Tone::Normal | Tone::Muted => "control".into(),
                    tone => format!("{}/18", named(*tone)),
                };
                let look = Frame { fill: Fill(vec![fill]), radius: 12, pad: Pad([3, 9, 3, 9]), place, ..Default::default() };
                frame(look, vec![short(text, *tone)])
            }
            Node::Progress { label, value } => {
                let value = (*value).clamp(0, 100);
                let top = row(Align::Baseline, vec![wide(words(label, 0, Tone::Normal)), short(format!("{value}%"), Tone::Muted)]);
                stack(6, vec![top, bar(value, 100, 6)])
            }
            Node::Chart { label, points } => {
                let most = points.iter().map(|p| p.value).max().unwrap_or(0);
                let cells = points.iter().flat_map(|p| {
                    let mut name = short(&p.label, Tone::Muted);
                    name.place.max = Some(Size::Px(140));
                    [name, bar(p.value, most, 8), short(p.value.to_string(), Tone::Normal)]
                });
                let columns = Some(Tracks::Each(vec![Size::Fit, Size::Fill(1), Size::Fit]));
                let grid = Frame { columns, gap: Gap(8, GAP), align: Some(Align::Center), ..Default::default() };
                panel(vec![strong(label), frame(grid, cells.collect())], GAP, self.roomy)
            }
            Node::List { items } => rows(items.iter().map(|i| (i.title.clone(), i.detail.clone(), i.badge.clone(), i.tone)).collect(), "Nothing here yet."),
            Node::Divider => line(),
            Node::Button { label, primary, action } => {
                let look = Frame {
                    fill: Fill(vec![if *primary { "accent" } else { "control" }.into()]),
                    radius: CONTROL_RADIUS,
                    pad: Pad([ABOVE, 16, CONTROL - ABOVE - Style::BODY.line_height(), 16]),
                    // Always something that can be pressed, even without a command.
                    action: if action.is_null() { Value::Bool(false) } else { action.clone() },
                    // So that buttons with a letter or nothing on them still line up, as on a board.
                    place: Place { width: Some(Size::Fit), min: Some(Size::Px(MIN_BUTTON)), ..Default::default() },
                    ..Default::default()
                };
                let text = Text { text: label.clone(), bold: Some(true), lines: 1, align: Some(Align::Center), ..Default::default() };
                frame(look, vec![Item::new(Kind::Text(Cow::Owned(text)), Place::default())])
            }
            Node::Files => self.live(
                || self.data.files(),
                |files| files.iter().map(|f| ROW + f.path.len()).sum(),
                |files| rows(files.into_iter().map(|f| (f.path, String::new(), amount(f.bytes), Tone::Normal)).collect(), "No files yet."),
            ),
            Node::Timers => self.live(
                || self.data.timers(),
                |timers| timers.iter().map(|t| ROW + t.label.len()).sum(),
                |timers| rows(timers.into_iter().map(|t| (t.label, String::new(), clock(t.secs_left), Tone::Normal)).collect(), "No timers running."),
            ),
            Node::File { path } => self.live(
                || self.data.file(path),
                |text| text.as_ref().map_or(0, String::len),
                |text| match text {
                    Some(text) => words(text, 0, Tone::Normal),
                    None => words(format!("{path} doesn't exist yet."), 0, Tone::Muted),
                },
            ),
        }
    }
}
