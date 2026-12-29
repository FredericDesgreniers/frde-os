//! The components that have a name of their own, each written in the primitives.
//! Nothing here can do what a model couldn't write itself.
use crate::{
    arrange::{Item, Kind},
    layout::{clock, Ctx, CONTROL, CONTROL_RADIUS, GAP},
    markdown::{blocks, mark, Block, Change, DONE, OPEN},
    prim::{Align, Cell, Fill, Flow, Frame, Gap, Icon, Pad, Place, Pos, Size, Span, Text, Tracks},
    Node, Style, Tone,
};
use alloc::{borrow::Cow, boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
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
/// A round button this large, which leads to the end of a conversation.
pub fn to_end(size: i32) -> Node {
    let icon = Node::Icon(crate::Icon { name: "arrow-down".into(), color: "text".into(), size: 18, ..Default::default() });
    let place = Place { height: Some(Size::Px(size)), ..Default::default() };
    Node::Frame(Box::new(Frame { fill: Fill(vec!["raised".into()]), border: "edge".into(), radius: size, justify: Some(Align::Center), align: Some(Align::Center), place, children: vec![icon], ..Default::default() }))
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

fn spans<'a>(spans: Vec<Span>, look: Text) -> Item<'a> {
    Item::new(Kind::Text(Cow::Owned(Text { spans, ..look })), Place::default())
}

fn sign<'a>(name: &str, color: &str) -> Item<'a> {
    let look = Frame { place: Place { width: Some(Size::Px(18)), ..Default::default() }, ..Default::default() };
    frame(look, vec![Item::new(Kind::Icon(Cow::Owned(Icon { name: name.into(), size: 14, color: color.into(), ..Default::default() })), Place::default())])
}

/// Columns of a table that say no more than this, in letters, are as wide as that.
const SHORT: usize = 18;

/// What a language model wrote.
fn written<'a>(all: Vec<Block>) -> Item<'a> {
    let size = |size| Text { size, bold: Some(true), ..Default::default() };
    // Points stand closer to each other than parts do.
    let mut parts: Vec<Item> = vec![];
    let mut points: Vec<Item> = vec![];
    for b in all {
        if !matches!(b, Block::Point(..)) && !points.is_empty() {
            parts.push(stack(6, core::mem::take(&mut points)));
        }
        parts.push(match b {
            Block::Point(far, mark, s) => {
                let mut mark = match mark.as_str() {
                    DONE => sign("square-check", "good"),
                    OPEN => sign("square", "muted"),
                    _ => words(mark, 0, Tone::Muted),
                };
                mark.place.min = Some(Size::Px(18));
                let both = Frame { flow: Flow::Row, gap: Gap(6, 6), align: Some(Align::Baseline), pad: Pad([0, 0, 0, far * 20]), ..Default::default() };
                points.push(frame(both, vec![mark, wide(spans(s, Text::default()))]));
                continue;
            }
            Block::Heading(deep, s) => {
                let above = Frame { pad: Pad([if parts.is_empty() { 0 } else { 8 }, 0, 0, 0]), ..Default::default() };
                frame(above, vec![spans(s, size(match deep { 1 => 20, 2 => 18, _ => 15 }))])
            }
            Block::Words(s) => spans(s, Text::default()),
            Block::Quote(all) => {
                let bar = Frame { fill: Fill(vec!["edge".into()]), radius: 2, place: Place { width: Some(Size::Px(3)), y: Some(Pos::Stretch), ..Default::default() }, ..Default::default() };
                let both = Frame { flow: Flow::Row, gap: Gap(12, 12), color: "muted".into(), ..Default::default() };
                frame(both, vec![frame(bar, vec![]), wide(written(all))])
            }
            Block::Code(language, s) => {
                let look = Frame { fill: Fill(vec!["control/60".into()]), radius: 10, pad: Pad([10, 12, 10, 12]), gap: Gap(4, 4), ..Default::default() };
                let name = (!language.is_empty()).then(|| short(language, Tone::Muted));
                frame(look, name.into_iter().chain([spans(s, Text { mono: true, ..Default::default() })]).collect())
            }
            Block::Diff(lines) => changes(lines),
            Block::Table(rows) => {
                let count = rows.first().map_or(1, Vec::len);
                // A column of numbers or names is as wide as they are, and those that say more share the rest.
                let long = |i: usize| rows.iter().filter_map(|r| r.get(i)).map(|s| s.iter().map(|s| s.text.chars().count()).sum::<usize>()).max().unwrap_or(0);
                let mut columns: Vec<Size> = (0..count).map(|i| if long(i) <= SHORT { Size::Fit } else { Size::Fill((long(i) / SHORT).min(3) as i32) }).collect();
                if columns.iter().all(|c| *c == Size::Fit) {
                    columns[count - 1] = Size::Fill(1);
                }
                let mut cells = vec![];
                for (i, row) in rows.into_iter().enumerate() {
                    cells.extend(row.into_iter().map(|s| spans(s, Text { bold: (i == 0).then_some(true), ..Default::default() })));
                    let mut below = line();
                    below.place.col = Some(Cell(1, count as i32));
                    cells.push(below);
                }
                frame(Frame { columns: Some(Tracks::Each(columns)), gap: Gap(8, 20), pad: Pad([4, 0, 4, 0]), ..Default::default() }, cells)
            }
            Block::Line => line(),
        });
    }
    if !points.is_empty() {
        parts.push(stack(6, points));
    }
    stack(10, parts)
}

/// What was added and removed: each line with its number, on a little of the colour that says which.
fn changes<'a>(mut lines: Vec<Change>) -> Item<'a> {
    // Above the first there is nothing left out that anyone should know of.
    if lines.first().is_some_and(|l| l.mark == '@' && l.text.iter().all(|s| s.text.is_empty())) {
        lines.remove(0);
    }
    let numbered = lines.iter().any(|l| l.line.is_some());
    let code = |text: String, color: &str| Item::new(Kind::Text(Cow::Owned(Text { text, mono: true, color: color.into(), ..Default::default() })), Place::default());
    let kids = lines.into_iter().map(|l| {
        let fill = match l.mark {
            '+' => "good",
            '-' => "bad",
            _ => "",
        };
        // Which lines they are is quicker to see at the edge than by a colour behind the words.
        let mut edge = Frame { place: Place { width: Some(Size::Px(3)), y: Some(Pos::Stretch), ..Default::default() }, ..Default::default() };
        if !fill.is_empty() {
            edge.fill = Fill(vec![fill.into()]);
        }
        let mut parts = vec![frame(edge, vec![])];
        if l.mark == '@' {
            let about: String = l.text.iter().map(|s| s.text.as_str()).collect();
            parts.push(wide(code(format!("… {about}"), "muted")));
        } else {
            if numbered {
                let mut n = Item::new(Kind::Text(Cow::Owned(Text { text: l.line.map_or(String::new(), |n| n.to_string()), mono: true, lines: 1, color: "muted".into(), align: Some(Align::End), ..Default::default() })), Place::default());
                n.place.width = Some(Size::Px(32));
                parts.push(n);
            }
            let mut mark = code(l.mark.to_string(), match l.mark { '+' => "good", '-' => "bad", _ => "" });
            mark.place.width = Some(Size::Px(8));
            parts.push(mark);
            parts.push(wide(spans(l.text, Text { mono: true, ..Default::default() })));
        }
        let fill = if fill.is_empty() { Fill::default() } else { Fill(vec![format!("{fill}/4")]) };
        let above = if l.mark == '@' { 6 } else { 0 };
        frame(Frame { flow: Flow::Row, gap: Gap(8, 8), align: Some(Align::Start), pad: Pad([above, 12, above, 0]), fill, ..Default::default() }, parts)
    });
    frame(Frame { pad: Pad([6, 0, 6, 0]), ..Default::default() }, kids.collect())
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
            Node::Markdown { text, mark: words } => {
                let mut all = blocks(text);
                mark(&mut all, &words.to_lowercase());
                written(all)
            }
            Node::Icon(i) => Item::new(Kind::Icon(Cow::Borrowed(i)), i.place.clone()),
            Node::Input { place, .. } => Item::new(Kind::Input(n), (**place).clone()),
            Node::Canvas { .. } => Item::new(Kind::Canvas(n), Place::default()),
            Node::Map(m) => Item::new(Kind::Map(m), m.place.clone()),
            // Only a height is the most that it gets. With a width too, it's a place that stays as it is.
            Node::Picture(p) => {
                let height = p.place.height.filter(|h| p.place.width.is_some() || !matches!(h, Size::Px(_)));
                Item::new(Kind::Picture(p), Place { height, ..p.place.clone() })
            }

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
