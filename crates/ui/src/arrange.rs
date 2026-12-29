//! Where everything goes. Each step goes through the tree once: `needs` asks how
//! wide things want to be, `solve` gives them a width and learns their height,
//! `settle` gives them that height, and `emit` draws them.
//!
//! A width always comes from around something and a height from inside it, so no
//! box can stick out at the side, whatever a model writes.
use crate::{
    canvas::CLEAR,
    layout::{breaks_by, joins, well_broken, Called, Ctx, Scroll, Within, CONTROL},
    prim::{Align, Cell, Flow, Frame, Icon, Place, Pos, Size, Text, Tracks, MAX_TRACKS, SIZES},
    Font, Fonts, Map, Node, Op, Picture, Rect, Style, Target, Tone, What,
};
use alloc::{borrow::Cow, format, string::{String, ToString}, vec, vec::Vec};
use core::ops::Range;

/// Nothing wants to be wider than this, so that many together still fit in a number.
const WIDE: i32 = 100_000;

#[allow(clippy::large_enum_variant, reason = "almost everything is a box or a text, and a pointer to each would only add work. Not `expect`: with 32-bit pointers it is small enough")]
pub(crate) enum Kind<'a> {
    Frame(Cow<'a, Frame>, Vec<Item<'a>>),
    Text(Cow<'a, Text>),
    Icon(Cow<'a, Icon>),
    Input(&'a Node),
    Canvas(&'a Node),
    Map(&'a Map),
    Picture(&'a Picture),
}

/// A primitive that is to be placed.
pub(crate) struct Item<'a> {
    pub kind: Kind<'a>,
    pub place: Place,
    /// Whether it glows when an agent changes it.
    pub card: bool,
    pub needs: Option<(i32, i32)>,
}

/// One that has its size, and its place in the one around it.
pub(crate) struct Part<'a> {
    item: Item<'a>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// The height that shows all of it.
    whole: i32,
    /// From its top to the line that its first text stands on.
    base: i32,
    kids: Vec<Part<'a>>,
    how: How,
    /// The size of what is in it, if it scrolls.
    inside: Option<(i32, i32)>,
}

enum How {
    Plain,
    /// The lines of a text, and the size it got.
    Lines(Vec<Range<usize>>, Style),
    /// Which children are on each line of a row, and how high that is.
    Rows(Vec<(Range<usize>, i32)>),
    /// The cell of each child, and what the rows need: a height and a share of the rest.
    Grid(Vec<Area>, Vec<Need>),
}

#[derive(Clone, Copy)]
struct Area {
    col: usize,
    row: usize,
    cols: usize,
    rows: usize,
}

/// What something asks for along one direction.
#[derive(Clone, Copy)]
struct Need {
    want: i32,
    least: i32,
    most: i32,
    /// Its share of what is left. With one, `want` doesn't count.
    share: i32,
}
impl Need {
    fn exactly(n: i32) -> Need {
        Need { want: n, least: n, most: n, share: 0 }
    }
}

/// Something smaller than this is a mark on the page, and has no shadow.
const FLOATS: i32 = 32;
/// The highest that anything can be.
const HIGHEST: i32 = 1_000_000;
/// In less than this, a word that doesn't fit is cut. In more, it's an address or the like, and goes on below.
const NARROW: i32 = 120;

/// What each gets of `room`. It's never more than that together.
fn divide(room: i32, needs: &[Need]) -> Vec<i32> {
    let room = room.max(0) as i64;
    let mut out: Vec<i64> = needs.iter().map(|n| if n.share > 0 { n.least } else { n.want.max(n.least) } as i64).collect();
    let total: i64 = out.iter().sum();
    if total > room {
        let soft: i64 = needs.iter().zip(&out).map(|(n, o)| o - n.least as i64).sum();
        let over = (total - room).min(soft);
        if soft > 0 {
            let mut seen = 0;
            for (o, n) in out.iter_mut().zip(needs) {
                let from = seen;
                seen += *o - n.least as i64;
                *o -= over * seen / soft - over * from / soft;
            }
        }
        let total: i64 = out.iter().sum();
        if total > room {
            let mut seen = 0;
            for o in &mut out {
                let from = seen;
                seen += *o;
                *o = room * seen / total - room * from / total;
            }
        }
    } else if needs.iter().any(|n| n.share > 0) {
        let mut open: Vec<bool> = needs.iter().map(|n| n.share > 0).collect();
        loop {
            let taken: i64 = out.iter().zip(&open).filter(|(_, open)| !**open).map(|(o, _)| *o).sum();
            let (free, shares) = (room - taken, needs.iter().zip(&open).filter(|(_, o)| **o).map(|(n, _)| n.share as i64).sum::<i64>());
            if shares == 0 {
                break;
            }
            // Those that need more than their share come first, and then those that take less.
            let fits = |n: &Need, short: bool| {
                let part = free * n.share as i64 / shares;
                if short { part >= n.least as i64 } else { part <= n.most.max(n.least) as i64 }
            };
            let mut settled = false;
            for short in [true, false] {
                for i in 0..needs.len() {
                    if !settled && open[i] && !fits(&needs[i], short) {
                        out[i] = if short { needs[i].least } else { needs[i].most.max(needs[i].least) } as i64;
                        open[i] = false;
                        settled = true;
                    }
                }
            }
            if !settled {
                let mut seen = 0;
                for (o, n) in out.iter_mut().zip(needs).zip(&open).filter(|(_, open)| **open).map(|(x, _)| x) {
                    let from = seen;
                    seen += n.share as i64;
                    *o = free * seen / shares - free * from / shares;
                }
                break;
            }
        }
    }
    out.into_iter().map(|n| n as i32).collect()
}

fn px(s: Option<Size>) -> Option<i32> {
    match s {
        Some(Size::Px(n)) => Some(n),
        _ => None,
    }
}
fn part(of: i32, hundredths: i32) -> i32 {
    (of as i64 * hundredths as i64 / 10_000) as i32
}

impl Part<'_> {
    /// A button beside something to type in is as high as that.
    fn match_field(&mut self) {
        let Kind::Frame(f, _) = &mut self.item.kind else { return };
        let missing = CONTROL - self.h;
        if f.action.is_null() || f.fill.0.is_empty() || self.item.place.height.is_some() || !(1..12).contains(&missing) {
            return;
        }
        f.to_mut().pad.0[0] += missing / 2;
        self.base += missing / 2;
        (self.h, self.whole) = (CONTROL, self.whole + missing);
    }

    pub fn height(&self) -> i32 {
        self.h
    }

    /// Where the last one begins, if it's the foot of the page that this is.
    pub fn foot(&self) -> Option<i32> {
        let foot = self.kids.last().filter(|k| matches!(&k.item.kind, Kind::Frame(f, _) if f.foot));
        let down = matches!(&self.item.kind, Kind::Frame(f, _) if f.flow == Flow::Column && !f.is_grid());
        foot.filter(|_| down).map(|k| k.y)
    }

    /// Where the part of the page is that someone should see first, if there is one.
    pub fn begins(&self) -> Option<i32> {
        self.kids.iter().find_map(|k| match &k.item.kind {
            Kind::Text(t) => t.spans.iter().any(|s| s.sought).then_some(k.y),
            _ => k.begins().map(|y| k.y + y),
        })
    }
}

impl<'a> Item<'a> {
    pub fn new(kind: Kind<'a>, place: Place) -> Item<'a> {
        Item { kind, place, card: false, needs: None }
    }
    /// Takes what is at the side of this page out of it.
    pub fn take_side(&mut self) -> Option<Item<'a>> {
        let Kind::Frame(_, kids) = &mut self.kind else { return None };
        let there = matches!(kids.first(), Some(Item { kind: Kind::Frame(s, _), .. }) if s.side);
        there.then(|| kids.remove(0))
    }
    pub fn across(&self, usual: i32) -> i32 {
        px(self.place.width).unwrap_or(usual)
    }
    /// A box of this height, in which the rest scrolls.
    pub fn made_high(mut self, h: i32) -> Item<'a> {
        if let Kind::Frame(f, _) = &mut self.kind {
            f.to_mut().scroll = Some(0);
        }
        self.place.height = Some(Size::Px(h));
        self
    }
    pub fn is_empty_box(&self) -> bool {
        matches!(&self.kind, Kind::Frame(_, kids) if kids.is_empty())
    }
    /// Whether it takes the width there is when nothing says how wide it is.
    fn spreads(&self) -> bool {
        match &self.kind {
            Kind::Input(_) | Kind::Map(_) => true,
            Kind::Canvas(n) => matches!(n, Node::Canvas { stretch: true, .. } | Node::Canvas { wide: true, .. }),
            _ => false,
        }
    }
}

/// How far to move something this large, to be at the start, middle or end.
fn offset(at: Pos, room: i32, size: i32) -> i32 {
    let free = (room - size).max(0);
    match at {
        Pos::Px(n) => n.min(free),
        Pos::Part(n) => part(room, n).min(free),
        Pos::Start | Pos::Stretch => 0,
        Pos::Center => free / 2,
        Pos::End => free,
    }
}
fn side(a: Option<Align>, otherwise: Pos) -> Pos {
    match a {
        None => otherwise,
        Some(Align::Start | Align::Baseline | Align::Between) => Pos::Start,
        Some(Align::Center) => Pos::Center,
        Some(Align::End) => Pos::End,
        Some(Align::Stretch) => Pos::Stretch,
    }
}

/// Part of a text that looks the same.
struct Run {
    /// Which bytes of the text it is.
    part: Range<usize>,
    style: Style,
    color: String,
    /// A name of something in code, between other words. It has a panel behind it.
    code: bool,
    sought: bool,
}
type Runs = Vec<Run>;
/// The room at both sides of a name in code, inside of its panel.
const AIR: i32 = 4;

fn style_of(t: &Text) -> Style {
    let wanted = match t.size {
        0 if t.mono => 13,
        0 => 15,
        n => n.clamp(1, 999),
    };
    let size = SIZES.into_iter().min_by_key(|s| (*s as i32 - wanted).abs()).unwrap_or(15);
    let bold = t.bold.unwrap_or(size >= 20);
    Style { font: if t.mono { Font::Mono } else if bold { Font::Semibold } else { Font::Regular }, size, even: false }.about(&t.plain())
}

fn runs(t: &Text, style: Style) -> Runs {
    let mut at = 0;
    let mut out = vec![];
    for s in &t.spans {
        let font = match s.bold {
            _ if s.mono => Font::Mono,
            Some(true) => Font::Semibold,
            Some(false) => Font::Regular,
            None => style.font,
        };
        let code = s.mono && !t.mono;
        // Its letters are wider and look larger than others of the same size.
        let size = if code { SIZES.into_iter().rev().find(|n| *n < style.size).unwrap_or(style.size) } else { style.size };
        out.push(Run { part: at..at + s.text.len(), style: Style { font, size, ..style }, color: s.color.clone(), code, sought: s.sought });
        at += s.text.len();
    }
    if out.is_empty() {
        out.push(Run { part: 0..t.text.len(), style, color: String::new(), code: false, sought: false });
    }
    out
}
fn run_at(runs: &Runs, at: usize) -> usize {
    runs.partition_point(|r| r.part.start <= at).max(1) - 1
}

/// How far the character at this byte of a text moves the pen, in 1/64 pixel.
fn step(fonts: &mut Fonts, runs: &Runs, at: usize, before: Option<char>, c: char) -> i32 {
    let run = &runs[run_at(runs, at)];
    // Two that look different don't belong closer together.
    let starts = at == run.part.start;
    let air = if run.code { (starts as i32 + (at + c.len_utf8() == run.part.end) as i32) * (AIR << 6) } else { 0 };
    fonts.step(run.style, before.filter(|_| !starts), c) + air
}

/// The pads of a frame this wide. They never take more than half of it from `content`, which is
/// as wide as what is inside would like to be.
fn sides(f: &Frame, w: i32, content: i32) -> (i32, i32) {
    let [_, r, _, l] = f.pad.0;
    if l + r <= (w / 2).max(w - content) { (l, r) } else { (w * l / (2 * (l + r)), w * r / (2 * (l + r))) }
}

/// What the columns or rows are. More than were given are as large as they need to be.
fn tracks(t: &Option<Tracks>, count: usize, room: i32, gap: i32) -> Vec<Size> {
    match t {
        None => vec![],
        Some(Tracks::Each(all)) => all.clone(),
        Some(Tracks::Same(n, size)) => vec![*size; *n as usize],
        Some(Tracks::Min(least)) => vec![Size::Fill(1); ((room + gap) / (least + gap).max(1)).clamp(1, MAX_TRACKS).min(count.max(1) as i32) as usize],
    }
}

/// Which cell each child of a grid is in. Those that don't say go to the next free one.
fn cells(kids: &[Item], cols: usize) -> (Vec<Area>, usize) {
    let mut taken: Vec<bool> = vec![];
    let mut out = vec![];
    let (mut row, mut col) = (0, 0);
    let last = MAX_TRACKS as usize;
    for k in kids {
        let of = |c: &Option<Cell>| c.map(|c| (c.0 as usize - 1, c.1 as usize));
        let (at_col, at_row) = (of(&k.place.col), of(&k.place.row));
        let start = at_col.map(|c| c.0.min(cols - 1));
        let (wide, high) = (at_col.map_or(1, |c| c.1.min(cols - start.unwrap_or(0))), at_row.map_or(1, |r| r.1));
        let free = |taken: &Vec<bool>, r: usize, c: usize| {
            c + wide <= cols && (r..r + high).all(|r| (c..c + wide).all(|c| !taken.get(r * cols + c).copied().unwrap_or(false)))
        };
        let (r, c) = match (at_row, start) {
            (Some((r, _)), Some(c)) => (r, c),
            (Some((r, _)), None) => (r, (0..cols).find(|c| free(&taken, r, *c)).unwrap_or(0)),
            (None, Some(c)) => {
                let mut r = row + (c < col) as usize;
                while r < last && !free(&taken, r, c) {
                    r += 1;
                }
                (row, col) = (r, c + wide);
                (r, c)
            }
            (None, None) => {
                while row < last && !free(&taken, row, col) {
                    col += 1;
                    if col >= cols {
                        (row, col) = (row + 1, 0);
                    }
                }
                (row, col)
            }
        };
        let (r, high) = (r.min(last - 1), high.min(last - r.min(last - 1)));
        taken.resize(taken.len().max((r + high) * cols), false);
        for r in r..r + high {
            taken[r * cols + c..][..wide].fill(true);
        }
        out.push(Area { col: c, row: r, cols: wide, rows: high });
    }
    let rows = out.iter().map(|a| a.row + a.rows).max().unwrap_or(0);
    (out, rows)
}

/// The start of each track, and where the one after the last would start.
fn starts(sizes: &[i32], gap: i32) -> Vec<i32> {
    let mut at = 0;
    let mut out = vec![0];
    for s in sizes {
        at += s + gap;
        out.push(at);
    }
    out
}

impl<'a> Ctx<'a> {
    fn longest(&mut self, text: &str, runs: &Runs, breaks: fn(char) -> bool) -> i32 {
        let (mut most, mut now, mut before) = (0, 0, None);
        for (i, c) in text.char_indices() {
            let wide = step(self.fonts, runs, i, before.replace(c), c);
            now = if breaks(c) { 0 } else { wide.saturating_add(now) };
            most = most.max(now);
        }
        most.saturating_add(63) >> 6
    }

    /// The narrowest that is any use, and the width that shows everything best.
    fn needs(&mut self, item: &mut Item<'a>) -> (i32, i32) {
        if let Some(known) = item.needs {
            return known;
        }
        let (mut least, mut best) = match &mut item.kind {
            Kind::Text(t) => {
                let (text, runs) = (t.plain(), runs(t, style_of(t)));
                let best = self.longest(&text, &runs, |c| c == '\n');
                let word = self.longest(&text, &runs, char::is_whitespace).min(200);
                (if t.lines == 1 { word.min(48) } else { word }, best)
            }
            Kind::Icon(i) => (icon_size(i), icon_size(i)),
            Kind::Input(_) => (120, 240),
            Kind::Map(_) => (160, 640),
            Kind::Picture(p) => {
                let best = p.sized(self.fonts, None, px(item.place.height)).0;
                (best.min(40), best)
            }
            Kind::Canvas(Node::Canvas { width, stretch, wide, .. }) => (if *stretch || *wide { 120 } else { *width }.min(*width).min(160), *width),
            Kind::Canvas(_) => (0, 0),
            Kind::Frame(f, kids) => {
                let inner = self.inner(f, kids);
                let pads = f.pad.0[1] + f.pad.0[3];
                let mut best = inner.1 + pads;
                if let (Some([a, b]), Some(Size::Px(h))) = (f.ratio, item.place.height) {
                    best = best.max((h as i64 * a.clamp(1, 1000) as i64 / b.clamp(1, 1000) as i64) as i32);
                }
                // What is on a button stays on one line if it can, unless it says how narrow it may get.
                let button = !f.action.is_null() && best <= 240 && item.place.min.is_none();
                let least = match f.scroll {
                    Some(n) => {
                        best = best.max(n + pads);
                        best.min(120)
                    }
                    None if button => best,
                    None => inner.0 + pads,
                };
                (least, best)
            }
        };
        if let Some(n) = px(item.place.width) {
            (least, best) = (n, n);
        }
        let most = px(item.place.max).unwrap_or(i32::MAX);
        let low = px(item.place.min).unwrap_or(0);
        best = best.min(most).max(low).clamp(0, WIDE);
        least = least.min(best).max(low);
        item.needs = Some((least, best));
        (least, best)
    }

    /// The same, for what is in a box.
    fn inner(&mut self, f: &Frame, kids: &mut [Item<'a>]) -> (i32, i32) {
        let across = if kids.is_empty() { 0 } else { f.gap.1 };
        if f.is_grid() {
            let sizes = tracks(&f.columns, kids.len(), 960, across);
            let cols = sizes.len().max(1);
            let (areas, _) = cells(kids, cols);
            let (mut low, mut high) = (vec![0; cols], vec![0; cols]);
            for (k, a) in kids.iter_mut().zip(areas) {
                let (l, h) = self.needs(k);
                if a.cols == 1 {
                    (low[a.col], high[a.col]) = (low[a.col].max(l), high[a.col].max(h));
                }
            }
            // Equal columns are as wide as the widest needs.
            let widest = sizes.iter().zip(&high).map(|(s, h)| if let Size::Fill(n) = s { h / n } else { 0 }).max().unwrap_or(0);
            for (i, s) in sizes.iter().enumerate() {
                match s {
                    Size::Px(n) => (low[i], high[i]) = (*n, *n),
                    Size::Fill(n) => (low[i], high[i]) = (low[i].min(40), widest.saturating_mul(*n).min(WIDE)),
                    _ => {}
                }
            }
            if let Some(Tracks::Min(n)) = f.columns {
                (low, high) = (vec![n], vec![n; kids.len().clamp(1, 4)]);
            }
            let gaps = |n: usize| across * (n as i32 - 1);
            (low.iter().sum::<i32>() + gaps(low.len()), high.iter().sum::<i32>() + gaps(high.len()))
        } else {
            let all: Vec<(i32, i32)> = kids.iter_mut().map(|k| {
                let (l, h) = self.needs(k);
                let x = if let Some(Pos::Px(x)) = k.place.x { x } else { 0 };
                (l + x, h + x)
            }).collect();
            let gaps = across * (all.len() as i32 - 1).max(0);
            let most = |f: fn(&(i32, i32)) -> i32| all.iter().map(f).max().unwrap_or(0);
            match f.flow {
                Flow::Row => (all.iter().map(|n| n.0).sum::<i32>() + gaps, all.iter().map(|n| n.1).sum::<i32>() + gaps),
                Flow::Wrap => (most(|n| n.0), all.iter().map(|n| n.1).sum::<i32>() + gaps),
                _ => (most(|n| n.0), most(|n| n.1)),
            }
        }
    }

    /// A text in lines of at most this width, and how large it is then.
    fn broken(&mut self, t: &Text, w: i32) -> (String, Style, Vec<Range<usize>>) {
        let text = t.plain();
        let mut style = style_of(t);
        // Rather a smaller text than a broken word. An address or a path has better places to break.
        while style.size > SIZES[0] && self.longest(&text, &runs(t, style), |c| c.is_whitespace() || joins(c)) > w {
            style.size = SIZES.into_iter().rev().find(|s| *s < style.size).unwrap_or(SIZES[0]);
        }
        let runs = runs(t, style);
        let fonts = &mut *self.fonts;
        let mut lines = breaks_by(&text, w, |i, before, c| step(fonts, &runs, i, before, c));
        if t.lines > 0 {
            let more = lines.len() > t.lines as usize;
            lines.truncate(t.lines as usize);
            // The last one is cut where its room ends, and not a whole word before that.
            if let Some(last) = lines.last_mut().filter(|_| more) {
                last.end = text[last.start..].find('\n').map_or(text.len(), |n| last.start + n).max(last.end);
            }
        } else {
            lines = well_broken(&text, w, lines, style.size >= 20, |i, before, c| step(fonts, &runs, i, before, c));
        }
        // Where there is no room for a word, its start says more than a column of letters.
        if w < NARROW {
            let space = |s: &str, end: bool| if end { s.ends_with(char::is_whitespace) } else { s.is_empty() || s.starts_with(char::is_whitespace) };
            if let Some(broken) = lines.iter().position(|l| !space(&text[..l.end], true) && !space(&text[l.end..], false)) {
                lines.truncate(broken + 1);
            }
        }
        (text, style, lines)
    }

    /// The width of a box around nothing but texts, once they are broken to fit in `room`. Lines
    /// end before the edge, and a bubble that is wider than its words looks like a mistake.
    fn hugged(&mut self, item: &Item<'a>, room: i32) -> i32 {
        let Kind::Frame(f, kids) = &item.kind else { return room };
        let plain = |k: &Item| matches!(&k.kind, Kind::Text(t) if t.lines == 0) && k.place.width.is_none() && !matches!(k.place.x, Some(Pos::Px(_)));
        if f.is_grid() || f.scroll.is_some() || !matches!(f.flow, Flow::Column) && kids.len() > 1 || kids.is_empty() || !kids.iter().all(plain) {
            return room;
        }
        let (left, right) = sides(f, room, room);
        let mut widest = 0;
        for k in kids {
            let Kind::Text(t) = &k.kind else { continue };
            let (text, style, lines) = self.broken(t, room - left - right);
            let runs = runs(t, style);
            for l in lines {
                let mut before = None;
                let long: i32 = text[l.clone()].trim_end().char_indices().map(|(i, c)| step(self.fonts, &runs, l.start + i, before.replace(c), c)).sum();
                widest = widest.max((long + 63) >> 6);
            }
        }
        room.min(widest + left + right)
    }

    /// The width of something that has `room` for itself. `whole` is what a percentage is of.
    fn width(&mut self, item: &mut Item<'a>, whole: i32, room: i32, stretch: bool) -> i32 {
        let (_, best) = self.needs(item);
        let fixed = matches!(item.kind, Kind::Icon(_) | Kind::Picture(_) | Kind::Canvas(Node::Canvas { stretch: false, wide: false, .. }));
        let w = match item.place.width {
            Some(Size::Px(n)) => n,
            Some(Size::Part(n)) => part(whole, n),
            Some(Size::Fill(_)) => room,
            None if stretch && !fixed => room,
            _ if best > room => self.hugged(item, room),
            _ => best,
        };
        w.min(px(item.place.max).unwrap_or(i32::MAX)).max(px(item.place.min).unwrap_or(0)).min(room).max(0)
    }

    pub(crate) fn solve(&mut self, mut item: Item<'a>, w: i32) -> Part<'a> {
        let place = item.place.clone();
        let nothing = Kind::Frame(Cow::Owned(Frame::default()), vec![]);
        let kind = core::mem::replace(&mut item.kind, nothing);
        let (mut h, base);
        let (mut kids, mut how) = (vec![], How::Plain);
        let mut inside = None;
        item.kind = match kind {
            Kind::Text(t) => {
                let (_, style, lines) = self.broken(&t, w);
                h = lines.len() as i32 * style.line_height();
                base = style.baseline();
                how = How::Lines(lines, style);
                Kind::Text(t)
            }
            Kind::Icon(i) => {
                h = icon_size(&i);
                base = h - h / 8;
                Kind::Icon(i)
            }
            Kind::Input(n) => {
                h = self.input_height(n, w);
                base = h - crate::layout::FIELD_FOOT;
                Kind::Input(n)
            }
            Kind::Canvas(n) => {
                h = match n {
                    Node::Canvas { height, wide: true, .. } => *height,
                    Node::Canvas { width, height, stretch, .. } if *width > w || *stretch => (*height as i64 * w as i64 / *width as i64) as i32,
                    Node::Canvas { height, .. } => *height,
                    _ => 0,
                }
                .max(1);
                base = h;
                Kind::Canvas(n)
            }
            Kind::Map(m) => {
                h = px(place.height).unwrap_or(crate::geo::HEIGHT);
                base = h;
                Kind::Map(m)
            }
            Kind::Picture(p) => {
                let high = px(place.height);
                h = p.sized(self.fonts, Some(w), high).1;
                // A place that has both sizes keeps them, whatever comes.
                if let (Some(high), Some(_)) = (high, place.width) {
                    h = high;
                }
                base = h;
                Kind::Picture(p)
            }
            Kind::Frame(mut f, mut items) => {
                let lone = matches!(&items[..], [Item { kind: Kind::Text(_) | Kind::Icon(_), .. }]);
                let content = self.inner(&f, &mut items).1;
                let (left, right) = sides(&f, w, content);
                let mut room = w - left - right;
                if let Some(keep) = f.scroll {
                    let (least, best) = self.inner(&f, &mut items);
                    // Of a row, nothing is squeezed.
                    let wants = if f.flow == Flow::Row && !f.is_grid() { best } else { least };
                    room = room.max(keep).max(wants.min(4000));
                    inside = Some((room + left + right, 0));
                }
                (h, kids, how) = self.solve_frame(&f, items, room);
                kids.iter_mut().for_each(|k| k.x += left);
                h += f.pad.0[0] + f.pad.0[2];
                // As round as this can only be meant as a circle.
                let missing = w - h;
                if lone && place.width == Some(Size::Px(w)) && place.height.is_none() && f.ratio.is_none() && f.radius >= w / 2 && missing > 0 && missing <= w / 4 {
                    f.to_mut().pad.0[0] += missing / 2;
                    h = w;
                }
                base = f.pad.0[0] + kids.first().map_or(0, |k| k.base);
                // Room for the bar that says where you are.
                if inside.is_some_and(|i| i.0 > w) {
                    h += 10;
                }
                if let Some([a, b]) = f.ratio {
                    h = h.max((w as i64 * b.clamp(1, 1000) as i64 / a.clamp(1, 1000) as i64) as i32);
                }
                Kind::Frame(f, vec![])
            }
        };
        // Many levels of large ones could otherwise be more than a number holds.
        let whole = h;
        h = h.min(HIGHEST).max(px(place.height).unwrap_or(0));
        if let Some(size) = &mut inside {
            size.1 = h;
            h = px(place.height).unwrap_or(h);
        }
        Part { item, x: 0, y: 0, w, h, whole, base, kids, how, inside }
    }

    fn solve_frame(&mut self, f: &Frame, mut items: Vec<Item<'a>>, room: i32) -> (i32, Vec<Part<'a>>, How) {
        let mut kids = Vec::with_capacity(items.len());
        let count = items.len() as i32;
        if f.is_grid() {
            // Many narrow columns can have less between them than was asked for.
            let sizes = tracks(&f.columns, items.len(), room, f.gap.1);
            let sizes = if sizes.is_empty() { vec![Size::Fill(1)] } else { sizes };
            let gap = f.gap.1.min(room / (2 * sizes.len() as i32));
            let (areas, used) = cells(&items, sizes.len());
            let mut needs: Vec<Need> = sizes.iter().map(|s| match s {
                Size::Px(n) => Need::exactly(*n),
                Size::Part(n) => Need::exactly(part(room, *n)),
                Size::Fill(n) => Need { want: 0, least: 0, most: i32::MAX, share: *n },
                Size::Fit => Need::exactly(0),
            }).collect();
            for (k, a) in items.iter_mut().zip(&areas) {
                if a.cols == 1 && sizes[a.col] == Size::Fit {
                    let (least, want) = self.needs(k);
                    let n = &mut needs[a.col];
                    (n.want, n.least) = (n.want.max(want), n.least.max(least));
                }
            }
            let widths = divide(room - gap * (sizes.len() as i32 - 1), &needs);
            let at = starts(&widths, gap);
            let across = side(f.justify, Pos::Stretch);
            for (mut k, a) in items.into_iter().zip(&areas) {
                let cell = at[a.col + a.cols] - gap - at[a.col];
                let pos = k.place.x.unwrap_or(across);
                let stretch = pos == Pos::Stretch || k.is_empty_box();
                let w = self.width(&mut k, cell, cell, stretch);
                let mut p = self.solve(k, w);
                p.x = at[a.col] + offset(pos, cell, w);
                kids.push(p);
            }
            let sizes = tracks(&f.rows, used, 0, 0);
            let mut rows = vec![Need { want: 0, least: 0, most: i32::MAX, share: f.rows.is_none() as i32 }; used.max(sizes.len())];
            for (r, s) in rows.iter_mut().zip(&sizes) {
                *r = match s {
                    Size::Px(n) => Need::exactly(*n),
                    Size::Fill(n) => Need { want: 0, least: 0, most: i32::MAX, share: *n },
                    _ => Need { want: 0, least: 0, most: i32::MAX, share: 0 },
                };
            }
            let down = f.gap.0;
            for spanning in [false, true] {
                for (k, a) in kids.iter().zip(&areas).filter(|(_, a)| (a.rows > 1) == spanning) {
                    let all = &mut rows[a.row..a.row + a.rows];
                    let missing = k.h - all.iter().map(|r| r.least).sum::<i32>() - down * (a.rows as i32 - 1);
                    // Rows of a fixed height keep it, and what doesn't fit is cut.
                    if let Some(r) = all.iter_mut().rev().find(|r| r.most == i32::MAX).filter(|_| missing > 0) {
                        r.least += missing;
                    }
                }
            }
            // Rows that share what is left are in proportion, also when nothing is.
            if f.rows.is_some() {
                let unit = rows.iter().filter(|r| r.share > 0).map(|r| (r.least + r.share - 1) / r.share).max().unwrap_or(0);
                rows.iter_mut().filter(|r| r.share > 0).for_each(|r| r.least = unit * r.share);
            }
            rows.iter_mut().for_each(|r| r.want = r.want.max(r.least));
            let h = rows.iter().map(|r| r.want).sum::<i32>() + down * (rows.len() as i32 - 1).max(0);
            return (h, kids, How::Grid(areas, rows));
        }
        match f.flow {
            Flow::Row | Flow::Wrap => {
                let gap = f.gap.1.min(room / (2 * count).max(1));
                let needs: Vec<Need> = items.iter_mut().map(|k| {
                    let (least, best) = self.needs(k);
                    let least = least.min(room);
                    let most = px(k.place.max).unwrap_or(i32::MAX);
                    match k.place.width {
                        Some(Size::Px(n)) => Need::exactly(n.min(room)),
                        Some(Size::Part(n)) => Need { want: part(room, n), least: least.min(part(room, n)), most, share: 0 },
                        Some(Size::Fill(n)) => Need { want: best, least, most, share: n },
                        None if k.spreads() => Need { want: best, least, most, share: 1 },
                        _ => Need { want: best, least, most, share: 0 },
                    }
                }).collect();
                let mut lines: Vec<Range<usize>> = vec![];
                let mut used = 0;
                for (i, n) in needs.iter().enumerate() {
                    let takes = if f.flow == Flow::Wrap { n.want.min(room) } else { n.least };
                    match lines.last_mut() {
                        Some(l) if used + gap + takes <= room => {
                            l.end = i + 1;
                            used += gap + takes;
                        }
                        _ => {
                            lines.push(i..i + 1);
                            used = takes;
                        }
                    }
                }
                let mut items = items.into_iter();
                let mut rows = vec![];
                for line in lines {
                    let n = line.len() as i32;
                    let widths = divide(room - gap * (n - 1), &needs[line.clone()]);
                    let free = room - gap * (n - 1) - widths.iter().sum::<i32>();
                    let (mut x, between) = match f.justify {
                        Some(Align::Center) => (free / 2, 0),
                        Some(Align::End) => (free, 0),
                        Some(Align::Between) if n > 1 => (0, free / (n - 1)),
                        _ => (0, 0),
                    };
                    for (mut k, w) in items.by_ref().take(line.len()).zip(widths) {
                        let tight = k.place.width == Some(Size::Fit) && self.needs(&mut k).1 > w;
                        let w = if tight { self.hugged(&k, w) } else { w };
                        let mut p = self.solve(k, w);
                        p.x = x;
                        x += w + gap + between;
                        kids.push(p);
                    }
                    if kids[line.clone()].iter().any(|k| matches!(k.item.kind, Kind::Input(_))) {
                        kids[line.clone()].iter_mut().for_each(Part::match_field);
                    }
                    let line_kids = &kids[line.clone()];
                    let mut h = line_kids.iter().map(|k| k.h).max().unwrap_or(0);
                    if f.align == Some(Align::Baseline) {
                        let base = line_kids.iter().map(|k| k.base).max().unwrap_or(0);
                        h = line_kids.iter().map(|k| base - k.base + k.h).max().unwrap_or(0);
                    }
                    rows.push((line, h));
                }
                let h = rows.iter().map(|r| r.1).sum::<i32>() + f.gap.0 * (rows.len() as i32 - 1).max(0);
                (h, kids, How::Rows(rows))
            }
            Flow::Layers => {
                let across = side(f.justify, Pos::Stretch);
                for mut k in items {
                    let pos = k.place.x.unwrap_or(across);
                    let from = match pos {
                        Pos::Px(n) => n.min(room - 1).max(0),
                        Pos::Part(n) => part(room, n).min(room - 1).max(0),
                        _ => 0,
                    };
                    let w = self.width(&mut k, room, room - from, pos == Pos::Stretch);
                    let mut p = self.solve(k, w);
                    p.x = from + if from == 0 { offset(pos, room, w) } else { 0 };
                    kids.push(p);
                }
                let bottom = |k: &Part| k.h + if let Some(Pos::Px(y)) = k.item.place.y { y } else { 0 };
                (kids.iter().map(bottom).max().unwrap_or(0), kids, How::Plain)
            }
            _ => {
                let across = side(f.align, Pos::Stretch);
                for mut k in items {
                    let pos = k.place.x.unwrap_or(across);
                    let stretch = pos == Pos::Stretch || k.is_empty_box();
                    let w = self.width(&mut k, room, room, stretch);
                    let mut p = self.solve(k, w);
                    p.x = offset(pos, room, w);
                    kids.push(p);
                }
                let h = kids.iter().map(|k| k.h).sum::<i32>() + f.gap.0 * (count - 1).max(0);
                (h, kids, How::Plain)
            }
        }
    }

    /// Give it a height, and with that everything in it a place.
    pub(crate) fn settle(&mut self, p: &mut Part<'a>, h: i32) {
        p.h = h.max(0);
        let Kind::Frame(f, _) = &p.item.kind else { return };
        let [mut top, _, mut bottom, _] = f.pad.0;
        // What scrolls has all the height it wants inside.
        let h = if let Some(size) = &mut p.inside {
            size.1 = p.h.max(p.whole.min(HIGHEST));
            size.1
        } else {
            p.h
        };
        // What is too low gives up its pads first.
        let short = p.whole - h;
        if short > 0 && top + bottom > 0 {
            let keep = (top + bottom - short).max(2.min(top + bottom));
            (top, bottom) = (keep * top / (top + bottom), keep - keep * top / (top + bottom));
        }
        let room = (h - top - bottom).max(0);
        let gap = f.gap.0;
        let tall = |k: &Part, room: i32, stretch: bool| {
            let k_h = k.item.place.height;
            match k_h {
                Some(Size::Fill(_)) => room,
                Some(Size::Part(n)) => part(room, n).max(k.whole.min(HIGHEST)),
                None if stretch || k.item.is_empty_box() && k.kids.is_empty() && k.h == 0 => room,
                _ => k.h,
            }
        };
        match &p.how {
            How::Grid(areas, rows) => {
                let mut rows = rows.clone();
                rows.iter_mut().filter(|r| r.share > 0).for_each(|r| r.want = r.least);
                let heights = divide(room - gap * (rows.len() as i32 - 1).max(0), &rows);
                let at = starts(&heights, gap);
                let down = side(f.align, Pos::Stretch);
                for (k, a) in p.kids.iter_mut().zip(areas) {
                    let cell = at[a.row + a.rows] - gap - at[a.row];
                    let pos = k.item.place.y.unwrap_or(down);
                    let h = tall(k, cell, pos == Pos::Stretch).min(cell);
                    k.y = top + at[a.row] + offset(pos, cell, h);
                    self.settle(k, h);
                }
            }
            How::Rows(lines) => {
                let mut y = top;
                let one = lines.len() == 1;
                let level = f.align == Some(Align::Baseline);
                let down = side(f.align, Pos::Center);
                for (line, h) in lines {
                    let line_h = if one { room } else { *h };
                    let kids = &mut p.kids[line.clone()];
                    let base = kids.iter().map(|k| k.base).max().unwrap_or(0);
                    for k in kids {
                        let pos = k.item.place.y.unwrap_or(down);
                        let h = tall(k, line_h, pos == Pos::Stretch).min(line_h);
                        k.y = y + if level { base - k.base } else { offset(pos, line_h, h) };
                        self.settle(k, h);
                    }
                    y += h + gap;
                }
            }
            _ if f.flow == Flow::Layers => {
                let down = side(f.align, Pos::Stretch);
                for k in &mut p.kids {
                    let pos = k.item.place.y.unwrap_or(down);
                    let from = match pos {
                        Pos::Px(n) => n.min(room),
                        Pos::Part(n) => part(room, n),
                        _ => 0,
                    };
                    let h = match k.item.place.height {
                        // Here the place decides, so that a long text can't move the rest.
                        Some(Size::Px(n)) => n,
                        Some(Size::Part(n)) => part(room, n),
                        Some(Size::Fill(_)) => room - from,
                        _ => tall(k, room, pos == Pos::Stretch),
                    }
                    .min(room - from);
                    k.y = top + from + if from == 0 { offset(pos, room, h) } else { 0 };
                    self.settle(k, h);
                }
            }
            _ => {
                let gaps = gap * (p.kids.len() as i32 - 1).max(0);
                let needs: Vec<Need> = p.kids.iter().map(|k| match k.item.place.height {
                    Some(Size::Fill(n)) => Need { want: k.h, least: k.h, most: i32::MAX, share: n },
                    Some(Size::Part(n)) => Need { want: part(room, n).max(k.whole.min(HIGHEST)), least: k.whole.min(HIGHEST), most: i32::MAX, share: 0 },
                    _ => Need::exactly(k.h),
                }).collect();
                let cut = needs.iter().map(|n| n.least).sum::<i32>() + gaps > room;
                // What comes first matters most.
                let heights = if cut { needs.iter().map(|n| n.least).collect() } else { divide(room - gaps, &needs) };
                let free = (room - gaps - heights.iter().sum::<i32>()).max(0);
                let (mut y, between) = match f.justify {
                    Some(Align::Center) => (free / 2, 0),
                    Some(Align::End) => (free, 0),
                    Some(Align::Between) if heights.len() > 1 => (0, free / (heights.len() as i32 - 1)),
                    _ => (0, 0),
                };
                for (k, h) in p.kids.iter_mut().zip(heights) {
                    k.y = top + y;
                    self.settle(k, h.min((room - y).max(0)));
                    y += h + gap + between;
                }
            }
        }
    }

    /// Draw it at `x, y`. `bg` is the colour behind it, and `fg` that of text which doesn't say its own.
    pub(crate) fn emit(&mut self, p: &Part<'a>, x: i32, y: i32, bg: u32, fg: Option<u32>) {
        let rect = Rect::new(x + p.x, y + p.y, p.w, p.h);
        if rect.w <= 0 || rect.h <= 0 {
            // Still counted, because cards are known by their number.
            self.skip(p, rect);
            return;
        }
        let cut = p.h < p.whole && p.inside.is_none();
        let (first, clip, within) = (self.scene.ops.len(), self.clip, self.within);
        if cut {
            self.clip = Some(clip.map_or(rect, |c| c.intersect(&rect)));
            if let Some(w) = &mut self.within {
                w.reach = w.reach.intersect(&rect);
            }
        }
        let on = self.on;
        self.emit_inside(p, rect, bg, fg);
        if let Some(hit) = self.on.filter(|_| self.on != on).and_then(|i| self.scene.hits.get_mut(i)) {
            hit.says.end = self.scene.says.len();
        }
        self.on = on;
        if cut {
            (self.clip, self.within) = (clip, within);
            self.group(first, rect, 0);
        }
    }

    /// Cut everything from this op on to this place.
    fn group(&mut self, first: usize, rect: Rect, radius: i32) {
        let mut ops = self.scene.ops.split_off(first);
        ops.iter_mut().for_each(|o| o.shift(-rect.x, -rect.y));
        self.scene.forget_caret(first);
        self.scene.ops.push(Op::Group { rect, radius, ops });
    }

    /// Draw what is in a box that scrolls, as far as it's scrolled.
    fn emit_scrolled(&mut self, p: &Part<'a>, size: (i32, i32), r: Rect, bg: u32, fg: Option<u32>) {
        let n = self.scene.scrolls.len();
        let seen = self.clip.map_or(r, |c| c.intersect(&r));
        // What is around it can cut it off, and then its end has to come further up to be seen.
        let room = if seen.is_empty() { r } else { Rect { w: seen.x + seen.w - r.x, h: seen.y + seen.h - r.y, ..r } };
        let most = ((size.0 - room.w).max(0), (size.1 - room.h).max(0));
        let at = self.scrolled.get(&n).map_or((0, 0), |a| (a.0.clamp(0, most.0), a.1.clamp(0, most.1)));
        self.scene.scrolls.push(Scroll { rect: seen, at, most });
        let (first, clip, within) = (self.scene.ops.len(), self.clip, self.within);
        let from = (r.x - at.0, r.y - at.1);
        self.clip = Some(seen);
        self.within = Some(Within { n, from, reach: if seen.is_empty() { seen } else { Rect::new(from.0, from.1, size.0, size.1) } });
        for k in &p.kids {
            self.emit(k, from.0, from.1, bg, fg);
        }
        (self.clip, self.within) = (clip, within);
        self.group(first, r, 0);
        // How much there is, and which part of it this is.
        let color = crate::canvas::see_through(self.theme.readable(self.theme.muted, bg), 40);
        let bar = |room: i32, all: i32, at: i32| {
            let long = (room as i64 * room as i64 / all.max(1) as i64).max(24) as i32;
            (at as i64 * (room - long) as i64 / (all - room).max(1) as i64, long)
        };
        if most.0 > 0 && room.w > 60 && room.h > 12 {
            let (x, w) = bar(room.w - 8, size.0 - 8, at.0);
            let rect = Rect::new(r.x + 4 + x as i32, r.y + room.h - 4, w, 3);
            self.scene.ops.push(Op::Panel { rect, radius: 1, border: color, fill: color });
        }
        if most.1 > 0 && room.h > 60 && room.w > 12 {
            let (y, h) = bar(room.h - 8, size.1 - 8, at.1);
            let rect = Rect::new(r.x + room.w - 4, r.y + 4 + y as i32, 3, h);
            self.scene.ops.push(Op::Panel { rect, radius: 1, border: color, fill: color });
        }
    }

    /// There is no room for this. Its cards still count, because they are known by their number.
    pub(crate) fn leave_out(&mut self, item: &Item<'a>) {
        if item.card {
            self.scene.card(Rect::default());
        }
        if let Kind::Frame(_, kids) = &item.kind {
            kids.iter().for_each(|k| self.leave_out(k));
        }
    }

    fn skip(&mut self, p: &Part<'a>, r: Rect) {
        self.unseen(&p.item.kind, r);
        if p.item.card {
            self.scene.card(Rect::default());
        }
        if p.inside.is_some() {
            self.scene.scrolls.push(Scroll::default());
        }
        p.kids.iter().for_each(|k| self.skip(k, Rect::new(r.x + k.x, r.y + k.y, k.w, k.h)));
    }

    fn color(&self, name: &str, bg: u32, fg: Option<u32>) -> u32 {
        let muted = name == "muted";
        let given = if name.is_empty() || muted { None } else { self.theme.color(name) };
        let color = match (given, fg) {
            (Some(c), _) => c,
            // On a colour of its own, muted is a quieter version of what is there.
            (None, Some(fg)) if muted => crate::canvas::mix(fg, bg, 64),
            (None, None) if muted => self.theme.muted,
            (None, fg) => fg.unwrap_or(self.theme.text),
        };
        self.theme.readable(color, bg)
    }

    fn emit_inside(&mut self, p: &Part<'a>, r: Rect, bg: u32, fg: Option<u32>) {
        let t = *self.theme;
        match &p.item.kind {
            Kind::Frame(f, _) => {
                let fills: Vec<u32> = f.fill.0.iter().filter_map(|c| t.fill(c)).collect();
                let edge = t.fill(&f.border);
                let radius = f.radius.clamp(0, 2000);
                match (&fills[..], edge) {
                    ([], None) => {}
                    ([], Some(edge)) => self.scene.ops.push(Op::Panel { rect: r, radius, border: edge, fill: CLEAR }),
                    ([fill], edge) if radius == 0 && edge.is_none() => self.scene.ops.push(Op::Fill { rect: r, color: *fill }),
                    ([fill], edge) => self.scene.ops.push(Op::Panel { rect: r, radius, border: edge.unwrap_or(*fill), fill: *fill }),
                    ([from, to, ..], edge) => {
                        self.scene.ops.push(Op::Shade { rect: r, radius, from: *from, to: *to });
                        if let Some(edge) = edge {
                            self.scene.ops.push(Op::Panel { rect: r, radius, border: edge, fill: CLEAR });
                        }
                    }
                }
                if p.item.card {
                    let seen = self.clip.map_or(r, |c| c.intersect(&r));
                    self.scene.card(seen);
                    // Something see-through would show its own shadow, and what is in a card doesn't float.
                    let solid = !fills.is_empty() && fills.iter().all(|c| c >> 24 < 40);
                    if solid && seen == r && r.w.min(r.h) >= FLOATS {
                        self.scene.lift_up(r, radius.min(r.w / 2).min(r.h / 2));
                    }
                }
                let over = |under: u32, c: u32| crate::canvas::mix(under, c, 256 - (c >> 24));
                let bg = match fills[..] {
                    [] => bg,
                    [one] => over(bg, one),
                    [from, to, ..] => over(bg, crate::canvas::mix(from, to, 128) | (from >> 24) << 24),
                };
                let fg = if !f.color.is_empty() {
                    t.color(&f.color)
                } else if fills.iter().any(|c| c >> 24 < 128) && t.readable(t.muted, bg) != t.muted {
                    // On a colour where our own don't work, start again from what does.
                    Some(t.readable(t.text, bg))
                } else {
                    fg
                };
                let focused = !f.action.is_null() && self.hit(r, radius, Target::Button { action: f.action.clone(), main: f.fill.0.first().is_some_and(|c| c == "accent") }, if f.label.is_empty() { Called::Itself } else { Called::Name(&f.label) });
                let first = self.scene.ops.len();
                if let Some(size) = p.inside {
                    self.emit_scrolled(p, size, r, bg, fg);
                } else {
                    p.kids.iter().for_each(|k| self.emit(k, r.x, r.y, bg, fg));
                }
                if self.scene.ops[first..].iter().any(|o| o.fills_corner(r, radius)) {
                    self.group(first, r, radius);
                    if let Some(edge) = edge {
                        self.scene.ops.push(Op::Panel { rect: r, radius, border: edge, fill: CLEAR });
                    }
                }
                if focused {
                    self.ring(r, radius);
                }
            }
            Kind::Text(text) => {
                let How::Lines(lines, style) = &p.how else { return };
                let (plain, runs) = (text.plain(), runs(text, *style));
                let name = match text.tone {
                    _ if !text.color.is_empty() => &text.color,
                    Tone::Normal => "",
                    Tone::Muted => "muted",
                    Tone::Accent => "accent",
                    Tone::Good => "good",
                    Tone::Warn => "warn",
                    Tone::Bad => "bad",
                };
                let color = self.color(name, bg, fg);
                let high = style.line_height();
                let shown = lines.len().min((r.h / high).max(1) as usize);
                for (n, line) in lines.iter().take(shown).enumerate() {
                    // The last line says so if there is more.
                    let more = n + 1 == shown && !plain[line.end..].trim().is_empty();
                    self.text_line(&plain, line.clone(), &runs, more, Rect::new(r.x, r.y + n as i32 * high, r.w, high), text, (*style, bg, color));
                }
            }
            Kind::Icon(i) => {
                let color = self.color(&i.color, bg, fg);
                let size = icon_size(i).min(r.w);
                if let Some(name) = crate::icon_names().find(|n| *n == i.name) {
                    let rect = Rect::new(r.x, r.y, size, size);
                    self.scene.ops.push(if i.spin { Op::Spin { rect, name, color, turn: 0 } } else { Op::Icon { rect, name, color } });
                    self.say(rect, name, What::Icon);
                }
            }
            Kind::Input(n) => self.input(n, r.x, r.y, r.w),
            Kind::Canvas(n) => self.picture(n, r.x, r.y, r.w),
            Kind::Map(m) => self.map(m, r),
            Kind::Picture(p) => self.image(p, r, px(p.place.height)),
        }
    }

    #[expect(clippy::too_many_arguments, reason = "a line of text has this much to say")]
    fn text_line(&mut self, plain: &str, line: Range<usize>, runs: &Runs, more: bool, r: Rect, t: &Text, (style, bg, color): (Style, u32, u32)) {
        let mut text = plain[line.clone()].trim_end().to_string();
        let wide = |fonts: &mut Fonts, s: &str| {
            let mut before = None;
            s.char_indices().map(|(i, c)| step(fonts, runs, line.start + i, before.replace(c), c)).sum::<i32>()
        };
        let mut width = wide(self.fonts, &text);
        let more = more || width > r.w << 6 && t.lines > 0;
        if more {
            let (mut used, mut before) = (wide(self.fonts, "…"), None);
            let end = text.char_indices().find(|(i, c)| {
                used += step(self.fonts, runs, line.start + i, before.replace(*c), *c);
                used > r.w << 6
            });
            text.truncate(end.map_or(text.len(), |(i, _)| i));
            text = format!("{}…", text.trim_end());
            width = wide(self.fonts, &text);
        }
        let rest = plain[line.start..].trim_end();
        // There isn't even room for one letter.
        if width > r.w << 6 {
            self.say(r, if more { rest } else { &text }, What::Text);
            return;
        }
        let width = (width + 63) >> 6;
        let from = r.x + offset(side(t.align, Pos::Start), r.w, width);
        let stands = style.baseline();
        let mut pen = 0;
        let mut at = 0;
        while at < text.len() {
            let run = &runs[run_at(runs, line.start + at)];
            // To where the next part begins. The dots belong to the last one.
            let last = run.part.end >= runs.last().map_or(0, |r| r.part.end);
            let end = if last { text.len() } else { (run.part.end - line.start).min(text.len()) };
            let end = text.floor_char_boundary(end).max(at + 1).min(text.len());
            let end = (end..=text.len()).find(|e| text.is_char_boundary(*e)).unwrap_or(text.len());
            let color = if run.color.is_empty() { color } else { self.color(&run.color, bg, None) };
            let (x, words) = (from + (pen >> 6), &text[at..end]);
            let mut air = (0, 0);
            if run.code {
                air = (if line.start + at == run.part.start { AIR } else { 0 }, if line.start + end == run.part.end { AIR } else { 0 });
                let long = (air.0 + self.fonts.width(run.style, words) + air.1).min(r.x + r.w - x);
                let (rect, fill) = (Rect::new(x, r.y + 1, long, r.h - 2), self.theme.control);
                self.scene.ops.push(Op::Panel { rect, radius: 5, border: fill, fill });
            }
            if run.sought {
                let rect = Rect::new(x + air.0, r.y + 1, self.fonts.width(run.style, words).min(r.x + r.w - x - air.0), r.h - 2);
                let fill = self.theme.fill("accent/40").unwrap_or(bg);
                self.scene.ops.push(Op::Panel { rect, radius: 3, border: fill, fill });
            }
            // What there is no room for is still said.
            let all = if more && end == text.len() { rest.get(at..).unwrap_or("…") } else { words };
            // Letters of two sizes stand on the same line.
            let down = stands - run.style.baseline();
            self.cut_line(x + air.0, r.y + down, run.style, color, words, all);
            pen += self.fonts.long(run.style, words) + ((air.0 + air.1) << 6);
            at = end;
        }
        if t.strike && width > 0 {
            self.scene.ops.push(Op::Fill { rect: Rect::new(from, r.y + r.h / 2 + 1, width.min(r.w), 1), color });
        }
    }
}

/// A few sizes, so that few have to be kept.
fn icon_size(i: &Icon) -> i32 {
    let wanted = if i.size == 0 { 18 } else { i.size.clamp(1, 999) };
    [12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64, 96].into_iter().min_by_key(|s| (s - wanted).abs()).unwrap_or(18)
}

#[cfg(test)]
mod tests {
    use crate::{layout, layout_scrolled, Canvas, Data, FileRow, Fonts, Node, Op, Rect, Scene, Theme, TimerRow, What};
    use alloc::{collections::BTreeMap, format, string::{String, ToString}, vec, vec::Vec};
    use fos_json::{json, Value};

    struct Nothing;
    impl Data for Nothing {
        fn files(&self) -> Vec<FileRow> { vec![] }
        fn timers(&self) -> Vec<TimerRow> { vec![] }
        fn file(&self, _: &str) -> Option<String> { None }
    }
    fn node(v: Value) -> Node {
        let n: Node = fos_json::from_value(v).unwrap();
        n.validate(&mut |_| Ok(())).unwrap();
        n
    }
    fn show(v: Value, width: i32) -> Scene {
        layout(&node(v), width, &mut Fonts::new(), &Theme::DARK, &Nothing, &BTreeMap::new(), None)
    }
    fn wrong(v: Value) -> String {
        match fos_json::from_value::<Node>(v) {
            Ok(n) => n.validate(&mut |_| Ok(())).unwrap_err().0,
            Err(e) => e.to_string(),
        }
    }
    /// Where everything filled with red is, also in what was cut.
    fn red(s: &Scene) -> Vec<Rect> {
        fn of(ops: &[Op], x: i32, y: i32, out: &mut Vec<Rect>) {
            for op in ops {
                match op {
                    Op::Fill { rect, color: 0xe5484d } => out.push(Rect { x: rect.x + x, y: rect.y + y, ..*rect }),
                    Op::Group { rect, ops, .. } => of(ops, x + rect.x, y + rect.y, out),
                    _ => {}
                }
            }
        }
        let mut out = vec![];
        of(&s.ops, 0, 0, &mut out);
        out
    }
    fn a(mut v: Value) -> Value {
        v["type"] = json!("box");
        v["fill"] = json!("red");
        v
    }

    #[test]
    fn a_schedule_is_a_grid() {
        let long = json!({"type": "text", "text": "Words that need far more room than half an hour has, whatever the size of the screen is"});
        let day = json!({"type": "grid", "columns": [50, "fill", "fill"], "rows": {"count": 48, "size": 20}, "gap": [0, 10], "children": [
            a(json!({"col": 2, "row": [3, 4]})), a(json!({"col": [2, 2], "row": 9, "children": [long]})), a(json!({"col": 3, "row": [4, 2]}))
        ]});
        let s = show(day, 470);
        // What is in it can't move the hours.
        assert_eq!(s.height, 960);
        assert_eq!(red(&s), [Rect::new(60, 40, 200, 80), Rect::new(60, 160, 410, 20), Rect::new(270, 60, 200, 40)]);
    }

    #[test]
    fn a_month_goes_on_after_its_first_day() {
        let days: Vec<Value> = (0..31).map(|d| a(if d == 0 { json!({"col": 3, "height": 10}) } else { json!({"height": 10}) })).collect();
        let r = red(&show(json!({"type": "grid", "columns": 7, "children": days}), 700));
        assert_eq!((r[0].x, r[0].y), (200, 0));
        assert_eq!((r[5].x, r[5].y), (0, 10));
        assert_eq!((r[30].x, r[30].y), (400, 40));
    }

    #[test]
    fn rows_share_and_then_break() {
        let row = json!({"type": "row", "gap": 10, "align": "stretch", "children": [
            a(json!({"width": 100, "height": 30})), a(json!({"width": "fill", "min": 200})), a(json!({"width": "2fr", "min": 200}))
        ]});
        assert_eq!(red(&show(row.clone(), 1020)), [Rect::new(0, 0, 100, 30), Rect::new(110, 0, 300, 30), Rect::new(420, 0, 600, 30)]);
        let narrow = red(&show(row, 320));
        assert_eq!(narrow.iter().map(|r| (r.x, r.w)).collect::<Vec<_>>(), [(0, 100), (110, 210)]);
        let cards: Vec<Value> = (0..5).map(|_| a(json!({"height": 10}))).collect();
        let cards = json!({"type": "grid", "columns": {"min": 200}, "gap": 10, "children": cards});
        let across = |w| red(&show(cards.clone(), w)).iter().filter(|r| r.y == 0).count();
        assert_eq!((across(1050), across(630), across(300)), (5, 3, 1));
    }

    #[test]
    fn layers_put_things_anywhere() {
        let map = json!({"type": "layers", "height": 200, "children": [
            a(json!({"x": "25%", "y": "50%", "width": 20, "height": 20})), a(json!({"x": "end", "y": "end", "width": "50%", "height": 10})), a(json!({"x": 390, "width": 100}))
        ]});
        assert_eq!(red(&show(map, 400)), [Rect::new(100, 100, 20, 20), Rect::new(200, 190, 200, 10), Rect::new(390, 0, 10, 200)]);
        let bars = json!({"type": "row", "height": 100, "align": "end", "children": [a(json!({"width": 10, "height": "60%"})), a(json!({"width": 10, "height": "100%"}))]});
        assert_eq!(red(&show(bars, 400)), [Rect::new(0, 40, 10, 60), Rect::new(10, 0, 10, 100)]);
    }

    /// The side is there when there is room for it, and then scrolls by itself. Cards keep their number either way.
    #[test]
    fn a_side_only_where_it_fits() {
        use crate::layout::SIDE_GAP;
        let press = |label: &str| json!({"type": "box", "height": 40, "action": {"do": label}, "label": label});
        let page = node(json!({"type": "box", "children": [
            {"type": "box", "side": true, "width": 9999, "children": [{"type": "card", "children": [press("a"), press("b"), press("c")]}]},
            {"type": "card", "children": [press("main")]}, {"type": "box", "side": true, "children": [press("not the first")]}]}));
        let at = |w: i32| layout_scrolled(&page, (w, 100), &mut Fonts::new(), &Theme::DARK, &Nothing, &BTreeMap::new(), None, &BTreeMap::new());
        let (wide, narrow) = (at(1200), at(899));
        assert_eq!((wide.side, narrow.side), (Some(400 + SIDE_GAP / 2), None));
        assert_eq!((wide.hits.len(), narrow.hits.len()), (5, 2));
        let shown = |s: &Scene| s.cards().map(|r| !r.is_empty()).collect::<Vec<_>>();
        assert_eq!((shown(&wide), shown(&narrow)), (vec![true, true], vec![false, true]));
        // The page isn't higher because of it, and it goes on below what shows.
        assert_eq!(wide.height, narrow.height);
        assert!(wide.scrolls[0].most.1 > 0 && wide.scrolls[0].rect.h == 100);
        assert!(wide.hits[3..].iter().all(|h| h.rect.x >= 400 + SIDE_GAP && h.rect.x + h.rect.w <= 1200), "{:?}", wide.hits);
        let inside = json!({"type": "box", "children": [{"type": "box", "side": true, "children": [{"type": "box", "scroll": true, "children": []}]}]});
        assert!(fos_json::from_value::<Node>(inside).unwrap().validate(&mut |_| Ok(())).is_err());
    }

    /// Only what turns is drawn again, and only where it can be seen.
    #[test]
    fn what_turns_says_where() {
        let sun = |spin: bool| json!({"type": "icon", "name": "sun", "size": 20, "spin": spin});
        let mut s = show(json!({"type": "box", "gap": 0, "children": [sun(true), sun(false), {"type": "box", "scroll": true, "height": 30, "gap": 0, "children": [sun(true), sun(true), sun(true)]}]}), 300);
        assert_eq!(s.spin(1), [Rect::new(0, 0, 20, 20), Rect::new(0, 40, 20, 20), Rect::new(0, 60, 20, 10)]);
        assert_eq!(s.spin(1), []);
        assert_eq!(s.spin(2).len(), 3);
    }

    /// What is cut can't be pressed where it can't be seen.
    #[test]
    fn nothing_hidden_can_be_pressed() {
        let press = |h: i32| json!({"type": "box", "height": h, "action": {"do": "x"}, "label": "Go"});
        let s = show(json!({"type": "grid", "rows": [50], "children": [{"type": "box", "children": [press(40), press(40), press(40)]}]}), 300);
        assert_eq!(s.hits.iter().map(|h| h.rect).collect::<Vec<_>>(), [Rect::new(0, 0, 300, 40), Rect::new(0, 40, 300, 10)]);
    }

    #[test]
    fn a_box_scrolls_when_there_is_no_room() {
        let press = |label: &str| json!({"type": "box", "height": 40, "action": {"do": "x"}, "label": label});
        let week = json!({"type": "grid", "columns": 5, "scroll": 500, "children": (0..5).map(|_| press("Day")).collect::<Vec<_>>()});
        // With room, there is nothing to scroll.
        assert_eq!(show(week.clone(), 800).scrolls[0].most, (0, 0));
        let n = node(week);
        let at = |x: i32| layout_scrolled(&n, (300, 0), &mut Fonts::new(), &Theme::DARK, &Nothing, &BTreeMap::new(), None, &BTreeMap::from([(0, (x, 0))]));
        let days = |x| at(x).hits.iter().map(|h| (h.rect.x, h.rect.w)).collect::<Vec<_>>();
        assert_eq!((at(0).scrolls[0].most, days(0)[..3].to_vec()), ((200, 0), vec![(0, 100), (100, 100), (200, 100)]));
        // The ones that can't be seen are still there to go to, by where they are.
        let last = &at(0).hits[4];
        assert!(last.rect.is_empty());
        assert_eq!(last.inside, Some((0, Rect::new(400, 0, 100, 40))));
        // Never further than the end.
        assert_eq!(days(9999)[2..], [(0, 100), (100, 100), (200, 100)]);
        // A row keeps the width of everything in it, and a height makes it go down.
        let row = json!({"type": "row", "scroll": true, "gap": 10, "align": "start", "children": [a(json!({"width": 200, "height": 5})), a(json!({"width": 200, "height": 5}))]});
        assert_eq!(red(&show(row, 300)), [Rect::new(0, 0, 200, 5), Rect::new(210, 0, 200, 5)]);
        let list = show(json!({"type": "box", "scroll": true, "height": 100, "children": (0..5).map(|_| press("One")).collect::<Vec<_>>()}), 300);
        assert_eq!((list.height, list.scrolls[0].most), (100, (0, 100)));
        assert!(wrong(json!({"type": "box", "scroll": true, "children": [{"type": "box", "scroll": 5, "children": []}]})).contains("inside another"));
    }

    fn texts(s: &Scene) -> Vec<String> {
        fn of(ops: &[Op], out: &mut Vec<String>) {
            for op in ops {
                match op {
                    Op::Text { text, .. } => out.push(text.clone()),
                    Op::Group { ops, .. } => of(ops, out),
                    _ => {}
                }
            }
        }
        let mut out = vec![];
        of(&s.ops, &mut out);
        out
    }

    /// What passes the checks can still add up to more than a number holds.
    #[test]
    fn the_largest_numbers_fit() {
        let long = json!({"type": "text", "spans": vec!["W".repeat(4000); crate::MAX_TEXT / 4000], "size": 64});
        let line = json!({"type": "canvas", "width": 1, "height": 9, "stretch": true, "shapes": [{"line": [-10000, -10000, 10000, 10000], "color": "red"}]});
        let shares = json!(["1fr", {"count": 399, "size": "100fr"}]);
        for v in [
            long.clone(),
            line,
            json!({"type": "row", "children": vec![json!({"type": "row", "columns": shares, "children": [{"type": "text", "text": "W".repeat(4000), "size": 64}]}); 9]}),
            json!({"type": "row", "children": [long]}),
        ] {
            let mut px = vec![0; 2000 * 300];
            show(v, 2000).draw(&mut Canvas::new(&mut px, 2000, 300, 2000), &mut Fonts::new(), Rect::new(0, 0, 2000, 300), 0);
        }
    }

    /// How much a page can show counts all text together, and says what to do.
    #[test]
    fn a_page_has_room_for_so_much_text() {
        let page = |more: usize| json!({"type": "column", "children": [{"type": "text", "text": "a".repeat(crate::MAX_TEXT / 2)}, {"type": "text", "text": "b".repeat(crate::MAX_TEXT / 2 + more)}]});
        node(page(0));
        assert!(wrong(page(1)).contains("512 KB of text at once: show a part"));
    }

    /// A small view can't make the page larger than the memory by showing the same again and again.
    #[test]
    fn live_data_shares_the_room_of_a_page() {
        struct Large;
        impl Data for Large {
            fn files(&self) -> Vec<FileRow> { (0..200).map(|n| FileRow { path: format!("file {n}"), bytes: n }).collect() }
            fn timers(&self) -> Vec<TimerRow> { (0..64).map(|id| TimerRow { id, label: "tea".into(), secs_left: 9 }).collect() }
            fn file(&self, _: &str) -> Option<String> { Some("word ".repeat(crate::MAX_TEXT / 20)) }
        }
        for (what, times) in [(json!({"type": "file", "path": "a"}), 5), (json!({"type": "files"}), 13), (json!({"type": "timers"}), 41)] {
            let v = json!({"type": "column", "children": vec![what; 5000]});
            let s = layout(&node(v), 700, &mut Fonts::new(), &Theme::DARK, &Large, &BTreeMap::new(), None);
            let said = texts(&s);
            let left_out = said.iter().filter(|t| t.starts_with("There's too much on this page")).count();
            assert_eq!(left_out, 5000 - times);
            assert!(said.iter().map(String::len).sum::<usize>() < 2 * crate::MAX_TEXT);
        }
    }

    /// One box around everything says how wide the page is.
    #[test]
    fn a_page_is_as_wide_as_its_box() {
        let page = |v: Value| node(v).page();
        assert_eq!(page(json!({"type": "box", "children": []})), 1080);
        assert_eq!(page(json!({"type": "box", "max": 1600, "children": []})), 1600);
        assert_eq!(page(json!({"type": "box", "max": 600, "children": []})), 600);
        assert_eq!(page(json!({"type": "box", "max": 3999, "children": []})), 2000);
    }

    /// A bubble ends where its words do, also when they need more than one line.
    #[test]
    fn a_box_hugs_words_that_were_broken() {
        let words = "Yes! It's about 14 km, so let's start early.";
        let mut fonts = Fonts::new();
        let mut bubble = |around: &str, w: i32| {
            let v = json!({"type": around, "align": "end", "children": [
                {"type": "box", "width": "fit", "pad": [8, 12], "fill": "#e5484d", "children": [{"type": "text", "text": words}]}]});
            let s = layout(&node(v), w, &mut fonts, &Theme::DARK, &Nothing, &BTreeMap::new(), None);
            let longest = texts(&s).iter().map(|l| fonts.width(crate::Style::BODY, l)).max().unwrap();
            (red(&s)[0], texts(&s), longest)
        };
        for w in (130..500).step_by(3) {
            for around in ["column", "row"] {
                let (r, lines, longest) = bubble(around, w);
                assert_eq!(lines.join(" "), words);
                assert!((longest + 24..=longest + 26).contains(&r.w), "{} around {longest} in {w}", r.w);
                assert!(around == "row" || r.x + r.w == w);
            }
        }
    }

    /// Each knows its own words, also with another one in it or out of sight, and next to a drawing.
    #[test]
    fn words_belong_to_what_they_are_on() {
        let go = |of: fos_json::Value| json!({"type": "box", "action": {"do": "turn.stop"}, "children": of});
        let text = |t: &str| json!({"type": "text", "text": t});
        let page = node(json!({"type": "box", "children": [
            text("before"),
            go(json!([text("a"), go(json!([{"type": "icon", "name": "x"}, text("b")])), text("c")])),
            {"type": "canvas", "width": 90, "height": 40, "action": {"do": "turn.stop"}, "shapes": [{"text": "d", "at": [0, 0]}]},
            {"type": "box", "scroll": true, "height": 40, "children": [go(json!([text("e")])), {"type": "box", "height": 200}, go(json!([text("f")]))]},
            {"type": "box", "scroll": true, "height": 30, "children": [{"type": "box", "action": {"do": "turn.stop"}, "label": "h", "height": 50, "children": []}]},
            {"type": "grid", "columns": 1, "rows": {"count": 1, "size": 28}, "children": [{"type": "box", "gap": 8, "action": {"do": "turn.stop"}, "children": [text("i"), text("j")]}]},
            text("after"),
            {"type": "box", "action": {"do": "turn.stop"}, "label": "g", "height": 20, "fill": "accent", "children": []},
            {"type": "text", "text": "One that is much too long for its line, and then says more", "lines": 1},
        ]}));
        let s = layout(&page, 300, &mut Fonts::new(), &Theme::DARK, &Nothing, &BTreeMap::new(), None);
        let on = |s: &Scene| s.hits.iter().map(|h| s.says[h.says.clone()].iter().map(|w| w.text.as_str()).collect()).collect::<Vec<String>>();
        assert_eq!(on(&s), ["axbc", "xb", "d", "e", "f", "h", "ij", "g"]);
        assert!(s.hits[4].rect.is_empty());
        assert!(!texts(&s).contains(&"j".to_string()));
        assert_eq!(s.says.iter().map(|s| s.text.as_str()).collect::<String>(), "beforeaxbcdefhijaftergOne that is much too long for its line, and then says more");
        assert_eq!(s.says.iter().filter(|s| s.what == What::Icon).count(), 1);
        // Scrolled, it's drawn elsewhere, and still in the same place.
        let far = layout_scrolled(&page, (300, 0), &mut Fonts::new(), &Theme::DARK, &Nothing, &BTreeMap::new(), None, &BTreeMap::from([(0, (0, 100)), (1, (0, 20))]));
        assert_eq!(on(&far), on(&s));
        let place = |s: &Scene| s.says.iter().map(|s| s.at).collect::<Vec<_>>();
        assert_eq!(place(&far), place(&s));
        assert_eq!(s.says[7].rect.y - far.says[7].rect.y, 100);
    }

    /// Pads that leave enough room for what is inside stay as they were asked for.
    #[test]
    fn one_letter_stands_in_the_middle() {
        let s = show(json!({"type": "row", "children": [{"type": "box", "width": 37, "pad": [8, 14], "fill": "#0000ff", "children": [{"type": "box", "height": 9, "fill": "#e5484d", "width": 9}]}]}), 300);
        assert_eq!((red(&s)[0].x, red(&s)[0].w), (14, 9));
    }

    #[test]
    fn a_word_without_room_is_cut_once() {
        let s = |w: i32| texts(&show(json!({"type": "box", "children": [{"type": "text", "text": "Accessibility audit", "size": 11, "width": w}]}), 300));
        assert_eq!(s(200), ["Accessibility audit"]);
        assert_eq!(s(80), ["Accessibility", "audit"]);
        let cut = s(40);
        assert!(cut.len() == 1 && cut[0].ends_with('…'), "{cut:?}");
        // One line is cut where its room ends, and not a whole word before that.
        let line = texts(&show(json!({"type": "box", "children": [{"type": "text", "text": "Accessibility audit", "size": 11, "width": 92, "lines": 1}]}), 300));
        assert!(line.len() == 1 && line[0].starts_with("Accessibility a") && line[0].ends_with('…'), "{line:?}");
    }

    #[test]
    fn a_wide_chart_keeps_its_height_and_its_words_apart() {
        let labels: Vec<Value> = (0..10).map(|i| json!({"text": format!("Day {i}"), "at": [i * 100, 180], "size": 11})).collect();
        let mut shapes = vec![json!({"rect": [450, 50, 100, 100], "color": "red"})];
        shapes.extend(labels);
        let chart = json!({"type": "canvas", "width": 1000, "height": 200, "wide": true, "shapes": shapes});
        let (large, small) = (show(chart.clone(), 1000), show(chart, 200));
        assert_eq!((large.height, small.height), (200, 200));
        assert_eq!(red(&small), [Rect::new(90, 50, 20, 100)]);
        assert_eq!((texts(&large).len(), texts(&small)[0].as_str()), (10, "Day 0"));
        assert!((3..8).contains(&texts(&small).len()), "{:?}", texts(&small));
    }

    #[test]
    fn short_ways_mean_the_same() {
        let long = json!({"type": "box", "justify": "center", "pad": 8, "fill": "accent", "action": {"do": "x"}, "width": 90, "children": [{"type": "text", "text": "Save", "align": "center"}]});
        assert_eq!(node(json!({"type": "text", "text": "Save", "pad": 8, "fill": "accent", "action": {"do": "x"}, "width": 90})), node(long));
        assert_eq!(node(json!({"type": "wrap", "gap": 8, "children": []})), node(json!({"type": "box", "flow": "wrap", "gap": 8, "children": []})));
        assert!(matches!(node(json!({"type": "row", "children": []})), Node::Row { .. }));
        // What is saved can be read again.
        let all = json!({"type": "box", "columns": [32, {"count": 2, "size": "25%"}, "2fr"], "rows": {"min": 80}, "gap": [4, 8], "pad": [1, 2, 3, 4], "ratio": [16, 9], "fill": ["red", "blue/20"], "align": "right", "col": [2, 3], "y": "50%", "children": [
            {"type": "text", "spans": ["a", {"text": "b", "bold": true}], "strike": true}, {"type": "icon", "name": "sun"}, {"type": "input", "name": "q", "width": "fill", "lines": 1}]});
        let n = node(all);
        assert_eq!(node(fos_json::to_value(&n)), n);
    }

    #[test]
    fn mistakes_are_explained() {
        for (v, why) in [
            (json!({"type": "box", "margin": 8, "children": []}), "Use `gap` and `pad`"),
            (json!({"type": "box", "fill": "blurple", "children": []}), "no colour \"blurple\""),
            (json!({"type": "box", "width": "wide", "children": []}), "isn't a size"),
            (json!({"type": "box", "action": {"do": "x"}, "children": []}), "needs text in it, or a `label`"),
            (json!({"type": "icon", "name": "unicorn"}), "no icon \"unicorn\""),
        ] {
            let got = wrong(v);
            assert!(got.contains(why), "{got}");
        }
        assert_eq!(node(json!({"type": "icon", "name": "trash-2", "action": {"do": "x"}})).press().unwrap().0, "trash-2".to_string());
    }
}
