use crate::{
    arrange::Kind,
    canvas::{see_through, CLEAR},
    glass::Halo,
    draw::{arc, curve, stroke, UNIT},
    prim::SIZES,
    maps::{draw_ground, draw_names},
    Canvas, Font, Fonts, Map, Moved, Node, Rect, Style, Theme, View, REACH,
};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::ops::Range;
use fos_json::Value;

pub const GAP: i32 = 12;
const RADIUS: i32 = 16;
/// How far the ring around what has the focus stands out.
pub(crate) const RING: i32 = 4;
pub(crate) const CONTROL_RADIUS: i32 = 12;
pub(crate) const CONTROL: i32 = 40;
/// Above the text in something to type in or press.
const FIELD_TOP: i32 = 9;
/// Below what the last line in an input stands on.
pub(crate) const FIELD_FOOT: i32 = CONTROL - FIELD_TOP - Style::BODY.baseline();
const MOST_LINES: i32 = 20;

/// The height of an input with this many lines.
fn field(lines: i32) -> i32 {
    CONTROL + (lines.clamp(1, MOST_LINES) - 1) * Style::BODY.line_height()
}

pub struct FileRow {
    pub path: String,
    pub bytes: usize,
}
pub struct TimerRow {
    pub id: u64,
    pub label: String,
    pub secs_left: u64,
}

/// Live system state that views can show.
pub trait Data {
    fn files(&self) -> Vec<FileRow>;
    fn timers(&self) -> Vec<TimerRow>;
    fn file(&self, path: &str) -> Option<String>;
    /// Where someone moved this map to, if they did.
    fn map(&self, _map: &Map) -> Option<Moved> {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Panel { rect: Rect, radius: i32, border: u32, fill: u32 },
    Fill { rect: Rect, color: u32 },
    Text { rect: Rect, style: Style, color: u32, text: String },
    Line { from: (i32, i32), to: (i32, i32), width: i32, color: u32 },
    /// Outlines that are filled in, and the area that they reach.
    Shape { rect: Rect, outlines: Vec<Vec<(i32, i32)>>, color: u32 },
    Icon { rect: Rect, name: &'static str, color: u32 },
    /// One that turns, and how far it is.
    Spin { rect: Rect, name: &'static str, color: u32, turn: i32 },
    /// From one colour at the top to another at the bottom.
    Shade { rect: Rect, radius: i32, from: u32, to: u32 },
    /// Around `rect`, which has the focus: this far outside of it.
    Ring { rect: Rect, radius: i32, out: i32, color: u32 },
    /// Drawn relative to `rect`, and clipped to it and to its round corners.
    Group { rect: Rect, radius: i32, ops: Vec<Op> },
    /// A picture from elsewhere, as large as `room` allows. `fresh` changes when there is something else to see, and `words` say what is missing.
    Picture { rect: Rect, from: String, room: (i32, i32), fresh: u64, missing: bool, words: String, radius: i32, fill: u32, ink: u32 },
    /// A map, or only the names on it. `fresh` changes when there is more to show.
    Map { rect: Rect, name: String, view: View, still: bool, fresh: u64, light: bool, names: bool },
}

impl Op {
    /// Where it can draw. Letters may reach a little out of their line.
    fn reach(&self) -> Rect {
        match self {
            Op::Panel { rect, .. } | Op::Fill { rect, .. } | Op::Group { rect, .. } => *rect,
            Op::Shape { rect, .. } | Op::Icon { rect, .. } | Op::Spin { rect, .. } | Op::Shade { rect, .. } | Op::Map { rect, .. } | Op::Picture { rect, .. } => *rect,
            Op::Ring { rect, out, .. } => rect.inset(-out),
            Op::Text { rect, style, .. } => rect.inset(-(style.size as i32)),
            Op::Line { from, to, width, .. } => {
                let (x, y) = (from.0.min(to.0), from.1.min(to.1));
                Rect::new(x, y, (from.0 - to.0).abs() + 1, (from.1 - to.1).abs() + 1).inset(-width - 1)
            }
        }
    }

    /// Whether this would show outside a round corner of the box it is in.
    pub(crate) fn fills_corner(&self, of: Rect, radius: i32) -> bool {
        let rect = match self {
            Op::Panel { rect, .. } | Op::Fill { rect, .. } | Op::Group { rect, .. } | Op::Shape { rect, .. } | Op::Shade { rect, .. } | Op::Map { rect, .. } | Op::Picture { rect, .. } => *rect,
            // Words and icons don't get that close.
            Op::Text { .. } | Op::Icon { .. } | Op::Spin { .. } | Op::Line { .. } | Op::Ring { .. } => return false,
        };
        // A corner is widest, about 3/10 of its radius, in the direction of the middle.
        let radius = radius.min(of.w / 2).min(of.h / 2);
        let at = |x: i32, y: i32| rect.contains(x, y);
        let (x, y, d) = (of.x + of.w - 1, of.y + of.h - 1, radius / 4);
        radius > 3 && (at(of.x + d, of.y + d) || at(x - d, of.y + d) || at(of.x + d, y - d) || at(x - d, y - d))
    }

    pub(crate) fn shift(&mut self, dx: i32, dy: i32) {
        match self {
            Op::Panel { rect, .. } | Op::Fill { rect, .. } | Op::Group { rect, .. } | Op::Text { rect, .. } | Op::Icon { rect, .. } | Op::Spin { rect, .. } | Op::Shade { rect, .. } | Op::Ring { rect, .. } | Op::Map { rect, .. } | Op::Picture { rect, .. } => {
                (rect.x, rect.y) = (rect.x + dx, rect.y + dy);
            }
            Op::Line { from, to, .. } => [from, to].into_iter().for_each(|p| *p = (p.0 + dx, p.1 + dy)),
            Op::Shape { rect, outlines, .. } => {
                (rect.x, rect.y) = (rect.x + dx, rect.y + dy);
                outlines.iter_mut().flatten().for_each(|p| *p = (p.0 + dx * UNIT, p.1 + dy * UNIT));
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// `called` is its name for people, `value` is the text in it, and `lines` are those on screen.
    Input { name: String, called: String, value: String, lines: Vec<InputLine> },
    /// `main` is what the page is for, and looks like it.
    Button { action: Value, main: bool },
    /// `scale` is how many canvas pixels there are to a number of screen pixels, across and down.
    Canvas { action: Value, scale: [(i32, i32); 2] },
    /// What it shows, and what pressing it does, if anything. `corner` is how far in it the hit begins.
    Map { name: String, view: View, action: Value, corner: (i32, i32) },
    /// Goes closer to the map of this name, or farther away.
    Zoom { map: String, by: i32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct InputLine {
    /// Its top, in the input's `rect`.
    pub y: i32,
    /// Where the caret can go: how many bytes come before each place, and its x in `rect`.
    pub stops: Vec<(usize, i32)>,
}

/// A box that scrolls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    /// What can be seen of it.
    pub rect: Rect,
    /// How far it's scrolled, across and down, and how far it can be.
    pub at: (i32, i32),
    pub most: (i32, i32),
}

/// The box that scrolls around what is being drawn.
#[derive(Clone, Copy)]
pub(crate) struct Within {
    pub n: usize,
    /// Where what is in it begins.
    pub from: (i32, i32),
    /// All that can come into sight.
    pub reach: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// What can be seen of it. Nothing, if it first has to be scrolled into sight.
    pub rect: Rect,
    /// The number of the box in which it scrolls, and where it is in there.
    pub inside: Option<(usize, Rect)>,
    /// Which of `Scene::says` are on it, also those that can't be seen.
    pub says: Range<usize>,
    /// How round its corners are.
    pub radius: i32,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Text,
    Title,
    /// By its name.
    Icon,
    /// What something to press is called, which isn't drawn.
    Label,
    /// What is in a picture.
    Picture,
}

/// Something that a page says.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub what: What,
    /// All of it, also if there is only room for a part.
    pub text: String,
    /// Where it's drawn.
    pub rect: Rect,
    /// Where it is, however far the box is scrolled that it's in.
    pub at: (i32, i32),
}

/// A laid-out view: what to draw, and what can be focused or clicked, in tab order.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub ops: Vec<Op>,
    pub hits: Vec<Hit>,
    /// All that says something, in the order it was drawn.
    pub says: Vec<Said>,
    /// Where the cards are, in the order of `Node::walk`.
    cards: Vec<Rect>,
    /// What stands above the page and drops a shadow on it, and how round its corners are.
    lifted: Vec<(Rect, i32)>,
    /// The boxes that scroll, in the same order.
    pub scrolls: Vec<Scroll>,
    /// Around what has the focus, and how round that is.
    ring: Option<(Rect, i32)>,
    /// Which op is the caret, if an input has the focus.
    caret: Option<usize>,
    pub height: i32,
    /// Where the part begins that stays in sight at the bottom, if there is one. It goes down to `height`.
    pub foot: Option<i32>,
    /// Where the part ends, across, that stays in sight at the left, if there is one. It begins at the top,
    /// whatever the rest is scrolled to.
    pub side: Option<i32>,
    /// Where the part is that someone should see first, if the page says so.
    pub begins: Option<i32>,
}

/// How far the shadow of a card reaches. Cards are 16 apart, and shouldn't all darken what is between them.
const CARD_REACH: i32 = 20;

impl Scene {
    /// Where the cards are, in the order of `Node::walk`. One that can't be seen is empty.
    pub fn cards(&self) -> impl Iterator<Item = Rect> + '_ {
        self.cards.iter().copied()
    }

    /// Unless it's in one that already does. What is in a box comes right after it.
    pub(crate) fn lift_up(&mut self, r: Rect, radius: i32) {
        if self.lifted.last().is_none_or(|(l, _)| l.intersect(&r) != r) {
            self.lifted.push((r, radius));
        }
    }

    pub(crate) fn card(&mut self, r: Rect) {
        self.cards.push(r);
    }

    /// It went into a group, together with everything from this op on.
    pub(crate) fn forget_caret(&mut self, first: usize) {
        self.caret = self.caret.filter(|c| *c < first);
    }

    /// Something that is partly to the left or to the right of a page this wide.
    fn sticks_out(&self, width: i32) -> Option<&Op> {
        self.ops.iter().find(|op| match op {
            Op::Panel { rect, .. } | Op::Fill { rect, .. } | Op::Text { rect, .. } | Op::Group { rect, .. } | Op::Icon { rect, .. } | Op::Spin { rect, .. } | Op::Shade { rect, .. } | Op::Shape { rect, .. } | Op::Ring { rect, .. } | Op::Map { rect, .. } | Op::Picture { rect, .. } => rect.x < 0 || rect.x + rect.w > width,
            Op::Line { from, to, .. } => from.0.min(to.0) < 0 || from.0.max(to.0) > width,
        })
    }

    /// The part to draw again when this takes the place of `old`.
    pub fn changed(&self, old: &Scene) -> Rect {
        let mut out = Rect::default();
        if self.ring != old.ring {
            out = [self.ring, old.ring].into_iter().flatten().fold(out, |out, (r, _)| out.around(&r.inset(-RING)));
        }
        // What a card stands on has its shadow.
        for i in 0..self.cards.len().max(old.cards.len()) {
            let (a, b) = (self.cards.get(i), old.cards.get(i));
            if a != b {
                out = [a, b].into_iter().flatten().filter(|r| !r.is_empty()).fold(out, |out, r| out.around(&r.inset(-REACH)));
            }
        }
        for i in 0..self.lifted.len().max(old.lifted.len()) {
            let (a, b) = (self.lifted.get(i), old.lifted.get(i));
            if a != b {
                out = [a, b].into_iter().flatten().fold(out, |out, (r, _)| out.around(&r.inset(-REACH)));
            }
        }
        for i in 0..self.ops.len().max(old.ops.len()) {
            let (a, b) = (self.ops.get(i), old.ops.get(i));
            if a != b {
                out = [a, b].into_iter().flatten().fold(out, |out, op| out.around(&op.reach()));
            }
        }
        out
    }

    /// Show or hide the caret, so that it can blink. Returns the part to draw again.
    pub fn show_caret(&mut self, shown: bool, t: &Theme) -> Rect {
        let new = if shown { t.fills[0] } else { CLEAR };
        match self.caret.and_then(|i| self.ops.get_mut(i)) {
            Some(Op::Fill { rect, color }) if *color != new => {
                *color = new;
                *rect
            }
            _ => Rect::default(),
        }
    }

    /// Turn what turns this far, in parts of `TURNS`. Returns each part to draw again.
    pub fn spin(&mut self, turn: i32) -> Vec<Rect> {
        let mut out = Vec::new();
        spin(&mut self.ops, turn, (0, 0), None, &mut out);
        out
    }

    /// Light up something to press that a pointer is on. `much` goes up to 255.
    pub fn light(&self, c: &mut Canvas, by: (i32, i32), r: Rect, radius: i32, much: u32, t: &Theme) {
        c.rounded(Rect { x: r.x + by.0, y: r.y + by.1, ..r }, radius, t.text | (255 - much.min(255)) << 24);
    }

    /// A bar in this place at the side, which says how far a page is scrolled: by how much, how much of it
    /// can be seen, and how high all of it is. `shown` goes up to 256.
    pub fn draw_bar(&self, c: &mut Canvas, side: Rect, (scroll, seen, all): (i32, i32, i32), shown: u32, t: &Theme) {
        let room = side.h - 12;
        if all <= seen || room < 80 {
            return;
        }
        let long = (room as i64 * seen as i64 / all as i64).max(36) as i32;
        let at = (scroll as i64 * (room - long) as i64 / (all - seen) as i64).clamp(0, (room - long) as i64) as i32;
        c.rounded(Rect::new(side.x + 2, side.y + 6 + at, 4, long), 2, t.muted | (255 - (shown * 140 / 256).min(255)) << 24);
    }

    /// Light up these cards, by their place in `cards`. `light` goes up to 256.
    pub fn light_cards(&self, c: &mut Canvas, by: (i32, i32), which: &[usize], light: u32, t: &Theme) {
        for (_, r) in self.cards().enumerate().filter(|(i, r)| which.contains(i) && !r.is_empty()) {
            let r = Rect { x: r.x + by.0, y: r.y + by.1, ..r };
            c.around(r, RADIUS, 0, t.lamp, light * 90 / 256);
            c.rounded(r, RADIUS, see_through(t.lamp, 100 - light * 9 / 256));
            c.outline(r, RADIUS, t.fills[0] | (255 - (light * 255 / 256)) << 24);
        }
    }

    /// Whether pictures have another size than before, such as when one came.
    pub fn pictures_turned_out(&self, before: &Scene) -> bool {
        let sizes = |s: &Scene| s.pictures().into_iter().map(|(_, r)| (r.w, r.h)).collect::<Vec<_>>();
        sizes(self) != sizes(before)
    }

    /// Where the pictures are on the page, and the address of each.
    pub fn pictures(&self) -> Vec<(String, Rect)> {
        let mut out = vec![];
        crate::picture::all(&self.ops, (0, 0), &mut out);
        out
    }

    /// Draw into `area`, which nothing can escape, scrolled down by `scroll`.
    pub fn draw(&self, canvas: &mut Canvas, fonts: &mut Fonts, area: Rect, scroll: i32) {
        self.parts(canvas, fonts, &[(area, scroll)]).draw(canvas, fonts, area, scroll);
    }

    /// The same for a picture that shows it in several parts, each scrolled this far. The maps in all
    /// of them share what one picture may take, so say all of them first.
    pub fn parts(&self, canvas: &Canvas, fonts: &mut Fonts, parts: &[(Rect, i32)]) -> Parts<'_> {
        let mut maps = vec![];
        for (area, scroll) in parts {
            maps_in_sight(&self.ops, area.intersect(&canvas.size), (area.x, area.y - scroll), &mut maps);
        }
        for (area, scroll) in parts {
            // What comes next when someone scrolls is there by then.
            let near = area.intersect(&canvas.size);
            let near = if near.is_empty() { near } else { Rect { y: near.y - near.h, h: near.h * 3, ..near } };
            crate::picture::want(&self.ops, canvas, near, (area.x, area.y - scroll), fonts);
        }
        if let Some(m) = &mut fonts.maps {
            m.picture(maps.iter().map(|(n, r)| (*n, r.times(canvas.scale()))), canvas.size.times(canvas.scale()));
        }
        Parts(self)
    }

    /// The shadows of the cards, from before they are drawn. They fall past the sides of the page.
    pub fn lift(&self, c: &mut Canvas, by: (i32, i32), t: &Theme) {
        if t.lift == 0 {
            return;
        }
        // One close by, where it touches the page, and a wider one from the light above.
        let mut halos: Vec<(i32, [Halo; 2])> = Vec::new();
        for (r, radius) in &self.lifted {
            let r = Rect { x: r.x + by.0, y: r.y + by.1, ..*r };
            if !c.shows(&r.inset(-CARD_REACH - 4)) {
                continue;
            }
            let known = halos.iter().position(|h| h.0 == *radius).unwrap_or_else(|| {
                halos.push((*radius, [(CARD_REACH, t.lift), (4, t.lift)].map(|(reach, strength)| Halo::new(*radius, reach, strength, c.scale()))));
                halos.len() - 1
            });
            let [wide, close] = &halos[known].1;
            c.halo(r, wide, 4, 0x0c2a34);
            c.halo(r, close, 1, 0x0c2a34);
        }
    }

    /// The ring around what has the focus, which stands out past the sides too.
    pub fn draw_ring(&self, c: &mut Canvas, by: (i32, i32), t: &Theme) {
        if let Some((r, radius)) = self.ring {
            c.ring(Rect { x: r.x + by.0, y: r.y + by.1, ..r }, radius, RING, t.accent);
        }
    }
}

/// A scene of which all parts that a picture shows are known.
pub struct Parts<'a>(&'a Scene);

impl Parts<'_> {
    /// Draw one of them.
    pub fn draw(&self, canvas: &mut Canvas, fonts: &mut Fonts, area: Rect, scroll: i32) {
        canvas.clipped(area, |c| draw(&self.0.ops, c, fonts, area, (area.x, area.y - scroll)))
    }
}

/// What turns in these, as far as the boxes around it show it.
fn spin(ops: &mut [Op], to: i32, by: (i32, i32), seen: Option<Rect>, out: &mut Vec<Rect>) {
    for op in ops {
        let (Op::Spin { rect, .. } | Op::Group { rect, .. }) = op else { continue };
        let r = Rect { x: rect.x + by.0, y: rect.y + by.1, ..*rect };
        let shows = seen.map_or(r, |s| s.intersect(&r));
        match op {
            Op::Spin { turn, .. } if *turn != to => {
                *turn = to;
                out.extend((!shows.is_empty()).then_some(shows));
            }
            Op::Group { ops, .. } => spin(ops, to, (r.x, r.y), Some(shows), out),
            _ => {}
        }
    }
}

/// The maps that show in this part of the screen, and where they are.
fn maps_in_sight<'a>(ops: &'a [Op], seen: Rect, by: (i32, i32), out: &mut Vec<(&'a str, Rect)>) {
    for op in ops {
        let (Op::Map { rect, .. } | Op::Group { rect, .. }) = op else { continue };
        let r = Rect { x: rect.x + by.0, y: rect.y + by.1, ..*rect };
        let part = r.intersect(&seen);
        match op {
            _ if part.is_empty() => {}
            Op::Map { name, names: false, .. } => out.push((name, r)),
            Op::Group { ops, .. } => maps_in_sight(ops, part, (r.x, r.y), out),
            _ => {}
        }
    }
}

fn draw(ops: &[Op], c: &mut Canvas, fonts: &mut Fonts, area: Rect, by: (i32, i32)) {
    let shift = |r: &Rect| Rect { x: r.x + by.0, y: r.y + by.1, ..*r };
    let visible = |r: &Rect| r.y + r.h > area.y && r.y < area.y + area.h;
    for op in ops {
        match op {
            Op::Panel { rect, radius, border, fill } => {
                let r = shift(rect);
                if visible(&r) {
                    c.panel(r, *radius, *border, *fill)
                }
            }
            Op::Fill { rect, color } => c.fill(shift(rect), *color),
            Op::Text { rect, style, color, text } => {
                let r = shift(rect);
                if visible(&r) {
                    c.text(fonts, *style, r.x, r.y, *color, text);
                }
            }
            Op::Ring { rect, radius, out, color } => {
                let r = shift(rect);
                c.ring(r, *radius, *out, *color)
            }
            Op::Shape { rect, outlines, color } => c.outlines(outlines, *rect, by, *color),
            Op::Map { rect, name, view, light, names: true, .. } => draw_names(c, fonts, shift(rect), name, view, *light),
            Op::Map { rect, name, view, still, light, .. } => draw_ground(c, fonts, shift(rect), name, view, *still, *light),
            Op::Picture { rect, .. } => crate::picture::draw(c, fonts, shift(rect), op),
            Op::Spin { rect, name, color, turn } => {
                let r = shift(rect);
                if visible(&r) {
                    c.spun(fonts, name, r, *turn, *color);
                }
            }
            Op::Icon { rect, name, color } => {
                let r = shift(rect);
                if visible(&r) {
                    c.icon(fonts, name, r, *color)
                }
            }
            Op::Shade { rect, radius, from, to } => {
                let r = shift(rect);
                if visible(&r) {
                    c.shade(r, *radius, *from, *to)
                }
            }
            Op::Line { from, to, width, color } => {
                let at = |p: &(i32, i32)| (p.0 + by.0, p.1 + by.1);
                c.line(at(from), at(to), *width, *color)
            }
            Op::Group { rect, radius, ops } => {
                let r = shift(rect);
                if visible(&r) {
                    c.clipped(r, |c| c.rounded_off(r, *radius, |c| draw(ops, c, fonts, area, (r.x, r.y))))
                }
            }
        }
    }
}

/// What is selected in a text, in bytes. Without a selection both are the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Where selecting began.
    pub anchor: usize,
    pub caret: usize,
}

impl Selection {
    pub const ALL: Selection = Selection { anchor: 0, caret: usize::MAX };

    /// Only a caret.
    pub fn at(place: usize) -> Selection {
        Selection { anchor: place, caret: place }
    }

    /// The same, but certainly between characters of this text.
    pub fn within(self, text: &str) -> Selection {
        Selection { anchor: text.floor_char_boundary(self.anchor), caret: text.floor_char_boundary(self.caret) }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}

/// The places where a caret can go in this part of a text: how many bytes of
/// the text come before each, and its x.
pub fn stops(fonts: &mut Fonts, style: Style, text: &str, part: Range<usize>) -> Vec<(usize, i32)> {
    let (mut at, mut pen) = (part.start, 0);
    let mut stops = vec![(at, 0)];
    let mut before = None;
    for c in text[part].chars() {
        at += c.len_utf8();
        pen += fonts.step(style, before.replace(c), c);
        stops.push((at, (pen + 63) >> 6));
    }
    stops
}

/// From where to where `marked` reaches over a line with these stops, if it does.
pub fn span(stops: &[(usize, i32)], marked: Range<usize>) -> Option<(i32, i32)> {
    let mut inside = stops.iter().filter(|(at, _)| marked.start <= *at && *at <= marked.end).map(|(_, x)| *x);
    let from = inside.next()?;
    inside.next_back().map(|to| (from, to))
}

/// Break text into lines no wider than `width`, splitting words only when they don't fit.
pub fn wrap(fonts: &mut Fonts, style: Style, text: &str, width: i32) -> Vec<String> {
    breaks(fonts, style, text, width).into_iter().map(|r| text[r].trim_end().to_string()).collect()
}

/// Where each line of `wrap` is in the text, with the spaces at its end.
pub fn breaks(fonts: &mut Fonts, style: Style, text: &str, width: i32) -> Vec<Range<usize>> {
    breaks_by(text, width, |_, before, c| fonts.step(style, before, c))
}

/// The same as `wrap`, for a text that is finished: its lines are about as long as each other,
/// or at least no word is left alone at the end.
pub fn wrap_well(fonts: &mut Fonts, style: Style, text: &str, width: i32, even: bool) -> Vec<String> {
    let mut advance = |_: usize, before, c| fonts.step(style, before, c);
    let lines = breaks_by(text, width, &mut advance);
    let lines = well_broken(text, width, lines, even, advance);
    lines.into_iter().map(|r| text[r].trim_end().to_string()).collect()
}

/// Break the same text into as many lines, but better. Not for what is still being written, whose
/// words would jump about.
pub(crate) fn well_broken(text: &str, width: i32, mut lines: Vec<Range<usize>>, even: bool, mut advance: impl FnMut(usize, Option<char>, char) -> i32) -> Vec<Range<usize>> {
    let whole = |lines: &[Range<usize>]| lines.iter().all(|l| l.end >= text.len() || text[..l.end].ends_with(char::is_whitespace) || text[l.end..].starts_with('\n'));
    if lines.len() < 2 || !whole(&lines) {
        return lines;
    }
    if even && lines.len() <= 5 {
        // As narrow as it can be without another line.
        let (mut low, mut high) = (width / 3, width);
        while high - low > 4 {
            let w = (low + high) / 2;
            let other = breaks_by(text, w, &mut advance);
            if other.len() == lines.len() && whole(&other) {
                (high, lines) = (w, other);
            } else {
                low = w;
            }
        }
        return lines;
    }
    let mut long = |r: Range<usize>| {
        let mut before = None;
        text[r.clone()].trim_end().char_indices().map(|(i, c)| advance(r.start + i, before.replace(c), c)).sum::<i32>() >> 6
    };
    for i in 1..lines.len() {
        let (above, last) = (lines[i - 1].clone(), lines[i].clone());
        let ends = last.end >= text.len() || text[last.end..].starts_with('\n');
        let alone = !text[last.clone()].trim_end().contains(' ');
        if !ends || !alone || above.end != last.start || long(last.clone()) * 4 > width {
            continue;
        }
        // One more word comes down to it, unless too little would be left up there.
        let Some(space) = text[above.clone()].trim_end().rfind(' ') else { continue };
        let at = above.start + space + 1;
        if long(above.start..at) * 5 >= width * 3 && long(at..last.end) <= width {
            (lines[i - 1].end, lines[i].start) = (at, at);
        }
    }
    lines
}

/// What holds the parts of an address, a path or a long name together.
pub(crate) fn joins(c: char) -> bool {
    matches!(c, '/' | '-' | '_' | '\\')
}

/// The same, when not all of it looks the same: `advance` gets where in the text a
/// character is and which one it stands after, and says how wide it is, in 1/64 pixel.
pub(crate) fn breaks_by(text: &str, width: i32, mut advance: impl FnMut(usize, Option<char>, char) -> i32) -> Vec<Range<usize>> {
    let limit = width.max(1) << 6;
    let mut lines = Vec::new();
    let (mut start, mut at) = (0, 0);
    for para in text.split('\n') {
        let mut used = 0;
        for word in para.split_inclusive(' ') {
            let mut before = None;
            let trimmed: i32 = word.trim_end().char_indices().fold(0, |sum, (i, c)| advance(at + i, before.replace(c), c).saturating_add(sum));
            if used > 0 && trimmed.saturating_add(used) > limit {
                lines.push(start..at);
                start = at;
                used = 0;
            }
            let mut before = None;
            // The last place in it where it can break well, and what the line had up to there.
            let mut good = None;
            for c in word.chars() {
                let mut a = advance(at, before.replace(c), c);
                if used > 0 && used + a > limit && c != ' ' {
                    let (to, had) = good.take().unwrap_or((at, used));
                    lines.push(start..to);
                    (start, used) = (to, used - had);
                    if used == 0 || used + a > limit {
                        if start < at {
                            lines.push(start..at);
                            start = at;
                        }
                        (used, a) = (0, advance(at, None, c));
                    }
                }
                at += c.len_utf8();
                used += a;
                if joins(c) {
                    good = Some((at, used));
                }
            }
        }
        lines.push(start..at);
        at += 1;
        start = at;
    }
    lines
}

/// Most text in an action with everything that was typed in its place, so that it fits in memory.
const MAX_FILLED: usize = 16 << 20;

/// Replace `{{field}}` in every string of an action with the field's value.
/// The result is still data: a value can never add commands or keys. `None` if its
/// text is too long, because a long value may go to many places.
pub fn fill_action(action: &Value, fields: &BTreeMap<String, String>) -> Option<Value> {
    fill(action, fields, &mut { MAX_FILLED })
}

fn fill(action: &Value, fields: &BTreeMap<String, String>, left: &mut usize) -> Option<Value> {
    Some(match action {
        Value::String(s) => {
            let mut out = String::new();
            let mut add = |part: &str| {
                *left = left.checked_sub(part.len())?;
                out.push_str(part);
                Some(())
            };
            let mut rest = s.as_str();
            while let Some(start) = rest.find("{{") {
                let Some(len) = rest[start + 2..].find("}}") else { break };
                add(&rest[..start])?;
                let name = rest[start + 2..start + 2 + len].trim();
                add(fields.get(name).map_or("", |v| v.as_str()))?;
                rest = &rest[start + 4 + len..];
            }
            add(rest)?;
            Value::String(out)
        }
        Value::Array(a) => a.iter().map(|v| fill(v, fields, left)).collect::<Option<_>>()?,
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| Some((k.clone(), fill(v, fields, left)?))).collect::<Option<_>>()?),
        other => other.clone(),
    })
}

pub(crate) struct Ctx<'a> {
    pub(crate) fonts: &'a mut Fonts,
    pub(crate) theme: &'a Theme,
    pub(crate) data: &'a dyn Data,
    fields: &'a BTreeMap<String, String>,
    focus: Option<(usize, Selection)>,
    pub(crate) scene: Scene,
    /// What can be seen of the box that is being drawn, if something cuts it.
    pub(crate) clip: Option<Rect>,
    pub(crate) within: Option<Within>,
    /// What can be pressed and is being drawn, by its number.
    pub(crate) on: Option<usize>,
    pub(crate) scrolled: &'a BTreeMap<usize, (i32, i32)>,
    /// Whether the page has room to spare, as it hasn't on a phone.
    pub(crate) roomy: bool,
    /// Bytes of live data that still fit on the page. A small view can ask for a large file many times.
    pub(crate) live: core::cell::Cell<usize>,
}

/// Lay a view out at the given width. `focus` is an index into [`Scene::hits`],
/// and what is selected if that is an input.
pub fn layout(
    node: &Node,
    width: i32,
    fonts: &mut Fonts,
    theme: &Theme,
    data: &dyn Data,
    fields: &BTreeMap<String, String>,
    focus: Option<(usize, Selection)>,
) -> Scene {
    layout_scrolled(node, (width, 0), fonts, theme, data, fields, focus, &BTreeMap::new())
}

/// How wide what is at the side of a page is, if it doesn't say, and the room between them.
const SIDE: i32 = 280;
pub(crate) const SIDE_GAP: i32 = 32;

/// The same, for a screen that shows this much of the page's height, with how far each box that scrolls is, by its place in [`Scene::scrolls`].
#[expect(clippy::too_many_arguments, reason = "each is a different thing that a page depends on")]
pub fn layout_scrolled(
    node: &Node,
    (width, high): (i32, i32),
    fonts: &mut Fonts,
    theme: &Theme,
    data: &dyn Data,
    fields: &BTreeMap<String, String>,
    focus: Option<(usize, Selection)>,
    scrolled: &BTreeMap<usize, (i32, i32)>,
) -> Scene {
    fonts.maps().begin();
    let mut cx = Ctx { fonts, theme, data, fields, focus, scene: Scene::default(), clip: None, within: None, on: None, scrolled, roomy: crate::roomy(width), live: crate::MAX_TEXT.into() };
    let mut item = cx.page(node);
    // Only the page itself has one, and not a card that is all there is.
    let side = if node.beside(i32::MAX) { item.take_side() } else { None };
    let across = side.as_ref().filter(|_| node.beside(width)).map(|s| s.across(SIDE).clamp(200, 400));
    let from = across.map_or(0, |w| w + SIDE_GAP);
    let main = if across.is_some() { (width - from).min(node.page()) } else { width };
    cx.roomy = crate::roomy(main);
    let mut page = cx.solve(item, main.max(1));
    let h = page.height();
    cx.settle(&mut page, h);
    // It comes first on the page, and cards are known by their number.
    match (side, across) {
        (Some(side), Some(w)) => {
            let high = if high > 0 { high } else { h };
            let mut part = cx.solve(side.made_high(high), w);
            cx.settle(&mut part, high);
            cx.emit(&part, 0, 0, theme.bg, None);
            cx.scene.side = Some(w + SIDE_GAP / 2);
        }
        (Some(side), None) => cx.leave_out(&side),
        _ => {}
    }
    cx.emit(&page, from + (width - from - main) / 2, 0, theme.bg, None);
    (cx.scene.height, cx.scene.foot, cx.scene.begins) = (h, page.foot(), page.begins());
    // Clipping hides what sticks out, so every test that shows a page looks for it here.
    // Narrower than on a screen of 320 pixels, not everything can fit.
    debug_assert!(width < 272 || cx.scene.sticks_out(width).is_none(), "off the side of {width}: {:?}", cx.scene.sticks_out(width));
    cx.scene
}

/// An input by its label, or else by what it asks for.
fn called(n: &Node) -> &str {
    let Node::Input { name, label, placeholder, .. } = n else { return "" };
    [label, placeholder].into_iter().find(|s| !s.is_empty()).unwrap_or(name)
}

/// What something to press or to type in is called.
pub(crate) enum Called<'a> {
    Name(&'a str),
    /// By what is on it.
    Itself,
}

fn said(style: Style) -> What {
    if style.size >= 18 && style.font == Font::Semibold { What::Title } else { What::Text }
}

impl Ctx<'_> {
    pub(crate) fn line(&mut self, x: i32, y: i32, style: Style, color: u32, text: &str) -> i32 {
        self.cut_line(x, y, style, color, text, text)
    }

    /// Without saying it.
    fn draw_line(&mut self, x: i32, y: i32, style: Style, color: u32, text: &str) {
        let rect = Rect::new(x, y, self.fonts.width(style, text), style.line_height());
        self.scene.ops.push(Op::Text { rect, style, color, text: text.to_string() });
    }

    /// Draw a `text` that is only a part of what it says.
    pub(crate) fn cut_line(&mut self, x: i32, y: i32, style: Style, color: u32, text: &str, all: &str) -> i32 {
        let w = self.fonts.width(style, text);
        self.draw_line(x, y, style, color, text);
        self.say(Rect::new(x, y, w, style.line_height()), all, said(style));
        w
    }

    /// Wrapped text. Returns the height used.
    fn para(&mut self, x: i32, y: i32, w: i32, style: Style, color: u32, text: &str) -> i32 {
        let mut h = 0;
        for l in wrap(self.fonts, style, text, w) {
            self.line(x, y + h, style, color, &l);
            h += style.line_height();
        }
        h
    }

    /// One line, cut with an ellipsis if it doesn't fit.
    pub(crate) fn fitted(&mut self, text: &str, style: Style, w: i32) -> String {
        let first = text.lines().next().unwrap_or("");
        let dots = self.fonts.step(style, None, '…');
        let (mut used, mut before) = (0, None);
        for (i, c) in first.char_indices() {
            used += self.fonts.step(style, before.replace(c), c);
            if used + dots > w << 6 && self.fonts.width(style, first) > w {
                return format!("{}…", &first[..i]);
            }
        }
        first.to_string()
    }

    /// Something that there is no room for at all is still on the page.
    pub(crate) fn unseen(&mut self, kind: &Kind, r: Rect) {
        match kind {
            Kind::Frame(f, _) if !f.action.is_null() => self.say(r, &f.label, What::Label),
            Kind::Frame(..) => {}
            Kind::Text(t) => self.say(r, &t.plain(), What::Text),
            Kind::Icon(i) => self.say(r, &i.name, What::Icon),
            Kind::Input(n) => {
                self.say(r, called(n), What::Label);
                self.say_typed(n, r);
            }
            Kind::Picture(p) => self.say(r, p.called(), What::Picture),
            Kind::Map(m) => {
                self.say(r, m.called(), What::Label);
                m.markers.iter().for_each(|m| self.say(r, &m.label, What::Text));
            }
            Kind::Canvas(n) => {
                let Node::Canvas { shapes, .. } = n else { return };
                shapes.iter().filter_map(|s| s.text.as_ref()).for_each(|t| self.say(r, t, What::Text));
            }
        }
    }

    /// What is typed in an input, or else what it asks for.
    fn say_typed(&mut self, n: &Node, r: Rect) {
        let Node::Input { name, value, placeholder, .. } = n else { return };
        let typed = self.fields.get(name).unwrap_or(value);
        let text = if typed.is_empty() { placeholder } else { typed }.clone();
        self.say(r, &text, What::Text);
    }

    pub(crate) fn say(&mut self, rect: Rect, text: &str, what: What) {
        if text.is_empty() {
            return;
        }
        let by = self.within.map_or((0, 0), |w| self.scene.scrolls[w.n].at);
        self.scene.says.push(Said { what, text: text.into(), rect, at: (rect.x + by.0, rect.y + by.1) });
    }

    pub(crate) fn hit(&mut self, rect: Rect, radius: i32, target: Target, called: Called) -> bool {
        let inside = self.within.filter(|w| !w.reach.intersect(&rect).is_empty());
        let inside = inside.map(|w| (w.n, Rect { x: rect.x - w.from.0, y: rect.y - w.from.1, ..rect }));
        let whole = rect;
        let rect = self.clip.map_or(rect, |c| c.intersect(&rect));
        let can = !rect.is_empty() || inside.is_some();
        let focused = can && self.focus.is_some_and(|(i, _)| i == self.scene.hits.len());
        if can {
            self.on = Some(self.scene.hits.len());
            self.scene.hits.push(Hit { rect, inside, says: self.scene.says.len()..self.scene.says.len(), radius, target });
        }
        if let Called::Name(label) = called {
            self.say(whole, label, What::Label);
        }
        focused
    }

    pub(crate) fn input_height(&mut self, n: &Node, w: i32) -> i32 {
        match n {
            Node::Input { label, .. } if !label.is_empty() => {
                field(self.input_lines(n, w)) + 4 + breaks(self.fonts, Style::CAPTION, label, w).len() as i32 * Style::CAPTION.line_height()
            }
            Node::Input { .. } => field(self.input_lines(n, w)),
            _ => CONTROL,
        }
    }

    /// How many lines it shows. A message to send grows as it's written, from its `height` up to `lines`.
    fn input_lines(&mut self, n: &Node, w: i32) -> i32 {
        let Node::Input { name, value, lines, send, place, .. } = n else { return 1 };
        if !*send || *lines <= 1 {
            return *lines;
        }
        let least = if let Some(crate::prim::Size::Px(h)) = place.height { 1 + (h - CONTROL).max(0) / Style::BODY.line_height() } else { 1 };
        let typed = self.fields.get(name).unwrap_or(value).clone();
        (self.rows(&typed, w - 24, *lines, None).len() as i32).max(least).min(*lines)
    }

    pub(crate) fn input(&mut self, n: &Node, x: i32, y: i32, w: i32) {
        let Node::Input { name, label, placeholder, value, lines, .. } = n else { return };
        // Nobody could type in less, or read its label.
        if w < 24 {
            self.unseen(&Kind::Input(n), Rect::new(x, y, w, 0));
            return;
        }
        let t = *self.theme;
        let mut h = 0;
        if !label.is_empty() {
            h += self.para(x, y, w, Style::CAPTION, t.muted, label) + 4;
        }
        let rect = Rect::new(x, y + h, w, field(self.input_lines(n, w)));
        let typed = self.fields.get(name).unwrap_or(value).clone();
        let marked = self.focus.filter(|(i, _)| *i == self.scene.hits.len()).map(|(_, s)| s.within(&typed));
        let room = w - 24;
        let shown = if *lines > 1 { self.rows(&typed, room, *lines, marked) } else { vec![self.one_row(&typed, room, marked)] };
        let shown: Vec<InputLine> = shown.into_iter().zip(0..).map(|(mut stops, i)| {
            stops.iter_mut().for_each(|(_, x)| *x += 12);
            InputLine { y: FIELD_TOP + i * Style::BODY.line_height(), stops }
        }).collect();
        let called = called(n);
        let focused = self.hit(rect, CONTROL_RADIUS, Target::Input { name: name.clone(), called: called.to_string(), value: typed.clone(), lines: shown.clone() }, Called::Name(called));
        // All of it, whichever part shows.
        self.say_typed(n, rect);
        // White in a white card is only seen by its edge.
        let border = if focused { t.accent } else if t.light { see_through(0x0c2a34, 74) } else { t.edge };
        if focused {
            // Thicker, so that it shows without relying on colour.
            self.scene.ops.push(Op::Ring { rect, radius: CONTROL_RADIUS, out: 1, color: border });
        }
        self.scene.ops.push(Op::Panel { rect, radius: CONTROL_RADIUS, border, fill: t.well });
        // As in the pill, it goes when someone types, and not before.
        if typed.is_empty() {
            let hint = self.fitted(placeholder, Style::BODY, room);
            self.draw_line(x + 12 + 2 * focused as i32, rect.y + FIELD_TOP, Style::BODY, t.muted, &hint);
        }
        let mut caret = None;
        for l in &shown {
            let ty = rect.y + l.y;
            if let Some((from, to)) = marked.and_then(|m| span(&l.stops, m.range())) {
                let rect = Rect::new(x + from, ty, to - from, Style::BODY.line_height());
                self.scene.ops.push(Op::Fill { rect, color: t.marked() });
            }
            let part = l.stops[0].0..l.stops[l.stops.len() - 1].0;
            self.draw_line(x + 12, ty, Style::BODY, t.text, &typed[part]);
            // At the end of one line and the start of the next, it's on the next.
            let at = marked.and_then(|m| l.stops.iter().find(|(at, _)| *at == m.caret));
            caret = at.map(|(_, at)| Rect::new(x + at, ty + 1, 2, 19)).or(caret);
        }
        if let Some(rect) = caret {
            self.scene.caret = Some(self.scene.ops.len());
            self.scene.ops.push(Op::Fill { rect, color: t.fills[0] });
        }
    }

    /// The part of a single line that shows: its end, unless the caret is before that.
    fn one_row(&mut self, typed: &str, room: i32, marked: Option<Selection>) -> Vec<(usize, i32)> {
        let mut stops = stops(self.fonts, Style::BODY, typed, 0..typed.len());
        let all = stops.last().map_or(0, |s| s.1);
        let first = stops.iter().position(|(at, x)| all - x <= room || marked.is_some_and(|m| m.caret == *at));
        stops.drain(..first.unwrap_or(0));
        let left = stops[0].1;
        stops.retain(|(_, x)| x - left <= room.max(0));
        stops.iter_mut().for_each(|(_, x)| *x -= left);
        stops
    }

    /// The lines that show of a longer text: its last ones, unless the caret is before those.
    fn rows(&mut self, typed: &str, room: i32, count: i32, marked: Option<Selection>) -> Vec<Vec<(usize, i32)>> {
        let all = breaks(self.fonts, Style::BODY, typed, room);
        let count = count.clamp(1, MOST_LINES) as usize;
        let last = all.len().saturating_sub(count);
        let first = marked.and_then(|m| all.iter().rposition(|l| l.start <= m.caret)).map_or(last, |l| l.min(last));
        all.into_iter().skip(first).take(count).map(|l| {
            let mut stops = stops(self.fonts, Style::BODY, typed, l);
            // Spaces at the end of a line hang over its edge.
            stops.iter_mut().for_each(|(_, x)| *x = (*x).min(room.max(0)));
            stops
        }).collect()
    }

    pub(crate) fn picture(&mut self, n: &Node, x: i32, y: i32, w: i32) {
        let Node::Canvas { width, height, background, shapes, action, stretch, wide } = n else { return };
        let t = *self.theme;
        // Too wide a picture is scaled down to fit.
        let scale = if *width > w || *stretch || *wide { (w, *width) } else { (1, 1) };
        // Only across, or both ways.
        let down = if *wide { (1, 1) } else { scale };
        let shrunk = w < *width;
        // Lines and text keep their size when a picture grows.
        let thin = |v: i32| if *wide || *stretch && w > *width { v } else { (v as i64 * scale.0 as i64 / scale.1 as i64) as i32 };
        let s = |v: i32| (v.clamp(-10_000, 10_000) as i64 * scale.0 as i64 / scale.1 as i64) as i32;
        // Down, and for sizes.
        let sy = |v: i32| (v.clamp(-10_000, 10_000) as i64 * down.0 as i64 / down.1 as i64) as i32;
        let rect = Rect::new(x, y, s(*width).max(1), sy(*height).max(1));
        let focused = !action.is_null() && {
            self.hit(rect, 8, Target::Canvas { action: action.clone(), scale: [(scale.1, scale.0), (down.1, down.0)] }, Called::Itself)
        };
        let fill = t.fill(background).unwrap_or(t.bg);
        let mut ops = Vec::with_capacity(shapes.len() + 1);
        ops.push(Op::Panel { rect: Rect::new(0, 0, rect.w, rect.h), radius: 8, border: fill, fill });
        for shape in shapes {
            let color = if shape.text.is_some() { t.color(&shape.color) } else { t.fill(&shape.color) }.unwrap_or(t.text);
            if let Some([x, y, w, h]) = shape.rect {
                // Scale the edges, so that neighbours still touch.
                let end = (s(x.saturating_add(w)), sy(y.saturating_add(h)));
                let rect = Rect::new(s(x), sy(y), (end.0 - s(x)).max(0), (end.1 - sy(y)).max(0));
                ops.push(match sy(shape.radius) {
                    ..=0 => Op::Fill { rect, color },
                    radius => Op::Panel { rect, radius: radius.min(200), border: color, fill: color },
                });
            }
            if let Some([x, y, r]) = shape.circle {
                let r = sy(r).clamp(0, 2000);
                let rect = Rect::new(s(x) - r, sy(y) - r, 2 * r, 2 * r);
                ops.push(Op::Panel { rect, radius: r, border: color, fill: color });
            }
            if let Some([x1, y1, x2, y2]) = shape.line {
                let width = thin(shape.width.clamp(1, 200)).max(1);
                ops.push(Op::Line { from: (s(x1), sy(y1)), to: (s(x2), sy(y2)), width, color });
            }
            // A path or an arc, in finer units than a pixel.
            let fine = |v: i32| (v.clamp(-10_000, 10_000) as i64 * UNIT as i64 * scale.0 as i64 / scale.1 as i64) as i32;
            let fine_y = |v: i32| (v.clamp(-10_000, 10_000) as i64 * UNIT as i64 * down.0 as i64 / down.1 as i64) as i32;
            let path = shape.path.as_ref().map(|p| p.iter().map(|[x, y]| (fine(*x), fine_y(*y))).collect::<Vec<_>>());
            let path = if shape.smooth { path.map(|p| curve(&p)) } else { path };
            let round = shape.arc.map(|[x, y, r, from, to]| {
                let center = (fine(x), fine_y(y));
                let mut points = arc(center, fine_y(r.clamp(0, 4000)), from, to);
                if shape.width <= 0 && (to as i64 - from as i64).abs() < 360 {
                    points.push(center);
                }
                points
            });
            for points in [path, round].into_iter().flatten().filter(|p| !p.is_empty()) {
                let mut outlines = vec![];
                if shape.width > 0 {
                    let width = if thin(1) == 1 { shape.width.min(400) * UNIT } else { fine(shape.width.min(400)) };
                    stroke(&points, width.max(UNIT), &mut outlines);
                } else {
                    outlines.push(points);
                }
                let of = |f: fn(&(i32, i32)) -> i32| {
                    let all = || outlines.iter().flatten().map(f);
                    (all().min().unwrap_or(0).div_euclid(UNIT), all().max().unwrap_or(0).div_euclid(UNIT) + 1)
                };
                let ((x1, x2), (y1, y2)) = (of(|p| p.0), of(|p| p.1));
                ops.push(Op::Shape { rect: Rect::new(x1, y1, x2 - x1, y2 - y1), outlines, color });
            }
            if let Some(text) = &shape.text {
                // A few fixed sizes, so that the glyph cache stays small.
                let wanted = if shape.size > 0 { if *stretch || *wide { shape.size.min(999) } else { s(shape.size) } } else { 15 };
                let size = SIZES.into_iter().min_by_key(|z| (*z as i32 - wanted).abs()).unwrap_or(15);
                let font = if size >= 20 { Font::Semibold } else { Font::Regular };
                let style = Style { font, size, even: false }.about(text);
                let (w, h) = (self.fonts.width(style, text), style.line_height());
                let (mut x, mut y) = (s(shape.at[0]), sy(shape.at[1]));
                if shape.center {
                    (x, y) = (x - w / 2, y - h / 2);
                }
                if *wide {
                    x = x.min(rect.w - w).max(0);
                }
                // What had room on a wider picture would now be written over each other.
                let at = Rect::new(x, y, w, h);
                self.say(Rect { x: at.x + rect.x, y: at.y + rect.y, ..at }, text, said(style));
                if (shrunk || *wide) && ops.iter().any(|o| matches!(o, Op::Text { rect, .. } if !rect.intersect(&at).is_empty())) {
                    continue;
                }
                ops.push(Op::Text { rect: at, style, color, text: text.clone() });
            }
        }
        self.scene.ops.push(Op::Group { rect, radius: 8, ops });
        if focused {
            self.ring(rect, 8);
        }
    }

    /// Show that this has the focus. A gap around it, so that it shows on any colour.
    pub(crate) fn ring(&mut self, rect: Rect, radius: i32) {
        // Where something would cut it off, it goes inside.
        if self.clip.is_some() {
            self.scene.ops.push(Op::Ring { rect, radius, out: 0, color: self.theme.accent });
        } else {
            self.scene.ring = Some((rect, radius));
        }
    }
}

/// How long that is, as a clock shows it.
pub fn clock(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}
