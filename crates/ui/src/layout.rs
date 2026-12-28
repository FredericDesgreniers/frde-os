use crate::{canvas::{see_through, CLEAR}, Canvas, Font, Fonts, Node, Rect, Style, Theme, Tone};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::ops::Range;
use serde_json::Value;

pub const GAP: i32 = 12;
const PAD: i32 = 16;
const RADIUS: i32 = 16;
const CONTROL_RADIUS: i32 = 11;
const CONTROL: i32 = 36;
/// So that buttons with a letter or nothing on them still line up, as on a board.
const MIN_BUTTON: i32 = 44;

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
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Panel { rect: Rect, radius: i32, border: u32, fill: u32 },
    Fill { rect: Rect, color: u32 },
    Text { rect: Rect, style: Style, color: u32, text: String },
    Line { from: (i32, i32), to: (i32, i32), width: i32, color: u32 },
    /// Drawn relative to `rect`, and clipped to it.
    Group { rect: Rect, ops: Vec<Op> },
}

impl Op {
    /// Where it can draw. Letters may reach a little out of their line.
    fn reach(&self) -> Rect {
        match self {
            Op::Panel { rect, .. } | Op::Fill { rect, .. } | Op::Group { rect, .. } => *rect,
            Op::Text { rect, style, .. } => rect.inset(-(style.size as i32)),
            Op::Line { from, to, width, .. } => {
                let (x, y) = (from.0.min(to.0), from.1.min(to.1));
                Rect::new(x, y, (from.0 - to.0).abs() + 1, (from.1 - to.1).abs() + 1).inset(-width - 1)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// `value` is the text in it, and `stops` the places on screen where the
    /// caret can go: how many bytes come before each, and its x in `rect`.
    Input { name: String, value: String, stops: Vec<(usize, i32)> },
    Button { action: Value },
    /// `scale` is how many canvas pixels there are to a number of screen pixels.
    Canvas { action: Value, scale: (i32, i32) },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub target: Target,
}

/// A laid-out view: what to draw, and what can be focused or clicked, in tab order.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub ops: Vec<Op>,
    pub hits: Vec<Hit>,
    /// Which ops are the backs of cards, stats and charts, in the order of `Node::walk`.
    cards: Vec<usize>,
    /// Which op is the caret, if an input has the focus.
    caret: Option<usize>,
    pub height: i32,
}

impl Scene {
    /// Where the cards, stats and charts are, in the order of `Node::walk`.
    pub fn cards(&self) -> impl Iterator<Item = Rect> + '_ {
        self.cards.iter().filter_map(|i| match self.ops.get(*i) {
            Some(Op::Panel { rect, .. }) => Some(*rect),
            _ => None,
        })
    }

    /// Something that is partly to the left or to the right of a page this wide.
    fn sticks_out(&self, width: i32) -> Option<&Op> {
        self.ops.iter().find(|op| match op {
            Op::Panel { rect, .. } | Op::Fill { rect, .. } | Op::Text { rect, .. } | Op::Group { rect, .. } => rect.x < 0 || rect.x + rect.w > width,
            Op::Line { from, to, .. } => from.0.min(to.0) < 0 || from.0.max(to.0) > width,
        })
    }

    /// The part to draw again when this takes the place of `old`.
    pub fn changed(&self, old: &Scene) -> Rect {
        let mut out = Rect::default();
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
        let new = if shown { t.accent } else { CLEAR };
        match self.caret.and_then(|i| self.ops.get_mut(i)) {
            Some(Op::Fill { rect, color }) if *color != new => {
                *color = new;
                *rect
            }
            _ => Rect::default(),
        }
    }

    /// Light up these cards, by their place in `cards`. `light` goes up to 256.
    pub fn light_cards(&self, c: &mut Canvas, by: (i32, i32), which: &[usize], light: u32, t: &Theme) {
        for (_, r) in self.cards().enumerate().filter(|(i, _)| which.contains(i)) {
            let r = Rect { x: r.x + by.0, y: r.y + by.1, ..r };
            c.around(r, RADIUS, 0, t.lamp, light * 90 / 256);
            c.rounded(r, RADIUS, see_through(t.lamp, 100 - light * 9 / 256));
            c.outline(r, RADIUS, t.accent | (255 - (light * 255 / 256)) << 24);
        }
    }

    /// Draw into `area`, which nothing can escape, scrolled down by `scroll`.
    pub fn draw(&self, canvas: &mut Canvas, fonts: &mut Fonts, area: Rect, scroll: i32) {
        canvas.clipped(area, |c| draw(&self.ops, c, fonts, area, (area.x, area.y - scroll)))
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
            Op::Line { from, to, width, color } => {
                let at = |p: &(i32, i32)| (p.0 + by.0, p.1 + by.1);
                c.line(at(from), at(to), *width, *color)
            }
            Op::Group { rect, ops } => {
                let r = shift(rect);
                if visible(&r) {
                    c.clipped(r, |c| draw(ops, c, fonts, area, (r.x, r.y)))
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
    for c in text[part].chars() {
        at += c.len_utf8();
        pen += fonts.advance(style, c);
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
    let limit = width.max(1) << 6;
    let mut lines = Vec::new();
    let (mut start, mut at) = (0, 0);
    for para in text.split('\n') {
        let mut used = 0;
        for word in para.split_inclusive(' ') {
            let trimmed: i32 = word.trim_end().chars().map(|c| fonts.advance(style, c)).sum();
            if used > 0 && used + trimmed > limit {
                lines.push(start..at);
                start = at;
                used = 0;
            }
            for c in word.chars() {
                let a = fonts.advance(style, c);
                if used > 0 && used + a > limit && c != ' ' {
                    lines.push(start..at);
                    start = at;
                    used = 0;
                }
                at += c.len_utf8();
                used += a;
            }
        }
        lines.push(start..at);
        at += 1;
        start = at;
    }
    lines
}

/// Most text in an action with everything that was typed in its place.
const MAX_FILLED: usize = 2 << 20;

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

struct Ctx<'a> {
    fonts: &'a mut Fonts,
    theme: &'a Theme,
    data: &'a dyn Data,
    fields: &'a BTreeMap<String, String>,
    focus: Option<(usize, Selection)>,
    scene: Scene,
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
    let mut cx = Ctx { fonts, theme, data, fields, focus, scene: Scene::default() };
    let h = cx.node(node, 0, 0, width.max(1));
    cx.scene.height = h;
    // Clipping hides what sticks out, so every test that shows a page looks for it here.
    // Narrower than on a screen of 320 pixels, not everything can fit.
    debug_assert!(width < 272 || cx.scene.sticks_out(width).is_none(), "off the side of {width}: {:?}", cx.scene.sticks_out(width));
    cx.scene
}

impl Ctx<'_> {
    fn tone(&self, t: Tone) -> u32 {
        match t {
            Tone::Normal => self.theme.text,
            Tone::Muted => self.theme.muted,
            Tone::Accent => self.theme.accent,
            Tone::Good => self.theme.good,
            Tone::Warn => self.theme.warn,
            Tone::Bad => self.theme.bad,
        }
    }

    fn line(&mut self, x: i32, y: i32, style: Style, color: u32, text: &str) -> i32 {
        let w = self.fonts.width(style, text);
        let rect = Rect::new(x, y, w, style.line_height());
        self.scene.ops.push(Op::Text { rect, style, color, text: text.to_string() });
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
    fn fitted(&mut self, text: &str, style: Style, w: i32) -> String {
        let first = text.lines().next().unwrap_or("");
        let dots = self.fonts.advance(style, '…');
        let mut used = 0;
        for (i, c) in first.char_indices() {
            used += self.fonts.advance(style, c);
            if used + dots > w << 6 && self.fonts.width(style, first) > w {
                return format!("{}…", &first[..i]);
            }
        }
        first.to_string()
    }

    fn stack(&mut self, children: &[Node], x: i32, y: i32, w: i32) -> i32 {
        let mut h = 0;
        for (i, c) in children.iter().enumerate() {
            if i > 0 {
                h += GAP;
            }
            h += self.node(c, x, y + h, w);
        }
        h
    }

    /// Width of components that size to their content. The rest share the space left.
    fn natural(&mut self, n: &Node) -> Option<i32> {
        match n {
            Node::Button { label, .. } => Some((self.fonts.width(Style::STRONG, label) + 28).max(MIN_BUTTON)),
            Node::Badge { text, .. } => Some(self.fonts.width(Style::CAPTION, text) + 16),
            _ => None,
        }
    }

    fn row(&mut self, children: &[Node], x: i32, y: i32, w: i32) -> i32 {
        let widths: Vec<_> = children.iter().map(|c| self.natural(c)).collect();
        let fixed: i32 = widths.iter().flatten().sum();
        let flexible = widths.iter().filter(|w| w.is_none()).count() as i32;
        let free = w - fixed - GAP * (children.len() as i32 - 1).max(0);
        if free < flexible * 120 {
            return self.stack(children, x, y, w);
        }
        let start = self.scene.ops.len();
        let (mut cx, mut tallest, mut spans) = (x, 0, Vec::new());
        for (c, natural) in children.iter().zip(widths) {
            let cw = natural.unwrap_or_else(|| free / flexible);
            let first = self.scene.ops.len();
            let h = self.node(c, cx, y, cw);
            spans.push((first, c.is_card()));
            tallest = tallest.max(h);
            cx += cw + GAP;
        }
        debug_assert!(start <= self.scene.ops.len());
        // Panels side by side get equal heights.
        for (first, is_panel) in spans {
            if is_panel {
                if let Some(Op::Panel { rect, .. }) = self.scene.ops.get_mut(first) {
                    rect.h = tallest;
                }
            }
        }
        tallest
    }

    /// Draw a panel sized to whatever `body` puts in it.
    fn panel(&mut self, x: i32, y: i32, w: i32, body: impl FnOnce(&mut Self, i32, i32, i32) -> i32) -> i32 {
        let at = self.scene.ops.len();
        let (border, fill) = (self.theme.edge, self.theme.card);
        self.scene.cards.push(at);
        self.scene.ops.push(Op::Panel { rect: Rect::default(), radius: RADIUS, border, fill });
        // Panels deep inside each other run out of width. Give up the margin first.
        let side = PAD.min((w - 1) / 2).max(0);
        let h = body(self, x + side, y + PAD, (w - 2 * side).max(1)) + 2 * PAD;
        if let Op::Panel { rect, .. } = &mut self.scene.ops[at] {
            *rect = Rect::new(x, y, w, h);
        }
        h
    }

    fn hit(&mut self, rect: Rect, target: Target) -> bool {
        let focused = self.focus.is_some_and(|(i, _)| i == self.scene.hits.len());
        self.scene.hits.push(Hit { rect, target });
        focused
    }

    fn bar(&mut self, x: i32, y: i32, w: i32, h: i32, part: i64, whole: i64) {
        let whole = whole.max(1);
        // Values come from a model, so they can be as large as i64 allows.
        let filled = (w as i128 * part.clamp(0, whole) as i128 / whole as i128) as i32;
        let (track, accent) = (self.theme.control, self.theme.accent);
        self.scene.ops.push(Op::Panel { rect: Rect::new(x, y, w, h), radius: h / 2, border: track, fill: track });
        if filled > 0 {
            let rect = Rect::new(x, y, filled, h);
            self.scene.ops.push(Op::Panel { rect, radius: h / 2, border: accent, fill: accent });
        }
    }

    /// Two-column rows separated by hairlines.
    fn rows(&mut self, rows: &[(String, String, String, Tone)], empty: &str, x: i32, y: i32, w: i32) -> i32 {
        if rows.is_empty() {
            return self.para(x, y, w, Style::BODY, self.theme.muted, empty);
        }
        let mut h = 0;
        for (i, (title, detail, side, tone)) in rows.iter().enumerate() {
            if i > 0 {
                let color = self.theme.edge;
                self.scene.ops.push(Op::Fill { rect: Rect::new(x, y + h + 7, w, 1), color });
                h += 15;
            }
            let side = self.fitted(side, Style::CAPTION, w / 3);
            let sw = self.fonts.width(Style::CAPTION, &side);
            if sw > 0 {
                let color = if *tone == Tone::Normal { self.theme.muted } else { self.tone(*tone) };
                self.line(x + w - sw, y + h + 1, Style::CAPTION, color, &side);
            }
            h += self.para(x, y + h, w - sw - GAP, Style::BODY, self.theme.text, title);
            if !detail.is_empty() {
                h += self.para(x, y + h, w - sw - GAP, Style::CAPTION, self.theme.muted, detail);
            }
        }
        h
    }

    fn node(&mut self, n: &Node, x: i32, y: i32, w: i32) -> i32 {
        let t = *self.theme;
        match n {
            Node::Column { children } => self.stack(children, x, y, w),
            Node::Row { children } => self.row(children, x, y, w),
            Node::Card { title, children } => self.panel(x, y, w, |cx, x, y, w| {
                let mut h = 0;
                if !title.is_empty() {
                    h += cx.para(x, y, w, Style::STRONG, t.text, title) + GAP;
                }
                h + cx.stack(children, x, y + h, w)
            }),
            Node::Heading { text } => self.para(x, y, w, Style::HEADING, t.text, text),
            Node::Text { text, tone, mono } => {
                let style = if *mono { Style::MONO } else { Style::BODY };
                self.para(x, y, w, style, self.tone(*tone), text)
            }
            Node::Stat { label, value, detail, tone } => self.panel(x, y, w, |cx, x, y, w| {
                let mut h = cx.para(x, y, w, Style::CAPTION, t.muted, label);
                h += cx.para(x, y + h, w, Style::FIGURE, cx.tone(*tone), value);
                if !detail.is_empty() {
                    h += cx.para(x, y + h, w, Style::CAPTION, t.muted, detail);
                }
                h
            }),
            Node::Badge { text, tone } => {
                let text = self.fitted(text, Style::CAPTION, w - 16);
                let bw = self.fonts.width(Style::CAPTION, &text) + 16;
                let rect = Rect::new(x, y, bw, 24);
                self.scene.ops.push(Op::Panel { rect, radius: 12, border: t.control, fill: t.control });
                self.line(x + 8, y + 3, Style::CAPTION, self.tone(*tone), &text);
                24
            }
            Node::Progress { label, value } => {
                let value = (*value).clamp(0, 100);
                let pct = format!("{value}%");
                let pw = self.fonts.width(Style::CAPTION, &pct);
                self.line(x + w - pw, y + 1, Style::CAPTION, t.muted, &pct);
                let h = self.para(x, y, w - pw - GAP, Style::BODY, t.text, label) + 4;
                self.bar(x, y + h, w, 8, value, 100);
                h + 8
            }
            Node::Chart { label, points } => self.panel(x, y, w, |cx, x, y, w| {
                let mut h = cx.para(x, y, w, Style::STRONG, t.text, label) + 8;
                let max = points.iter().map(|p| p.value).max().unwrap_or(0).max(1);
                let name_w = (w / 3).min(140);
                for p in points {
                    let name = cx.fitted(&p.label, Style::CAPTION, name_w);
                    cx.line(x, y + h, Style::CAPTION, t.muted, &name);
                    let value = cx.fitted(&p.value.to_string(), Style::CAPTION, w - name_w - GAP);
                    let vw = cx.fonts.width(Style::CAPTION, &value);
                    cx.line(x + w - vw, y + h, Style::CAPTION, t.text, &value);
                    let bar_w = w - name_w - vw - 2 * GAP;
                    if bar_w > 0 {
                        cx.bar(x + name_w + GAP, y + h + 3, bar_w, 12, p.value, max);
                    }
                    h += 24;
                }
                h
            }),
            Node::List { items } => {
                let rows: Vec<_> = items
                    .iter()
                    .map(|i| (i.title.clone(), i.detail.clone(), i.badge.clone(), i.tone))
                    .collect();
                self.rows(&rows, "Nothing here yet.", x, y, w)
            }
            Node::Divider => {
                self.scene.ops.push(Op::Fill { rect: Rect::new(x, y, w, 1), color: t.edge });
                1
            }
            Node::Input { name, label, placeholder, value } => {
                let mut h = 0;
                if !label.is_empty() {
                    h += self.para(x, y, w, Style::CAPTION, t.muted, label) + 4;
                }
                let rect = Rect::new(x, y + h, w, CONTROL);
                let typed = self.fields.get(name).unwrap_or(value).clone();
                let marked = self.focus.filter(|(i, _)| *i == self.scene.hits.len()).map(|(_, s)| s.within(&typed));
                let room = w - 24;
                // If it's too long, show its end, unless the caret is before that.
                let mut stops = stops(self.fonts, Style::BODY, &typed, 0..typed.len());
                let all = stops.last().map_or(0, |s| s.1);
                let first = stops.iter().position(|(at, x)| all - x <= room || marked.is_some_and(|m| m.caret == *at));
                stops.drain(..first.unwrap_or(0));
                let left = stops[0].1;
                stops.retain(|(_, x)| x - left <= room.max(0));
                stops.iter_mut().for_each(|(_, x)| *x += 12 - left);
                let shown = stops[0].0..stops[stops.len() - 1].0;
                let shown = typed[shown].to_string();
                let focused = self.hit(rect, Target::Input { name: name.clone(), value: typed.clone(), stops: stops.clone() });
                let border = if focused { t.accent } else { t.muted };
                self.scene.ops.push(Op::Panel { rect, radius: CONTROL_RADIUS, border, fill: t.well });
                let ty = y + h + 8;
                if typed.is_empty() && !focused {
                    let hint = self.fitted(placeholder, Style::BODY, room);
                    self.line(x + 12, ty, Style::BODY, t.muted, &hint);
                } else {
                    if let Some((from, to)) = marked.and_then(|m| span(&stops, m.range())) {
                        let rect = Rect::new(x + from, ty, to - from, Style::BODY.line_height());
                        self.scene.ops.push(Op::Fill { rect, color: t.marked() });
                    }
                    self.line(x + 12, ty, Style::BODY, t.text, &shown);
                    let caret = marked.and_then(|m| stops.iter().find(|(at, _)| *at == m.caret));
                    if let Some((_, at)) = caret {
                        let rect = Rect::new(x + 1 + at, ty + 1, 2, 18);
                        self.scene.caret = Some(self.scene.ops.len());
                        self.scene.ops.push(Op::Fill { rect, color: t.accent });
                    }
                }
                h + CONTROL
            }
            Node::Button { label, primary, action } => {
                let label = self.fitted(label, Style::STRONG, w - 28);
                let text = self.fonts.width(Style::STRONG, &label);
                let bw = (text + 28).max(MIN_BUTTON).min(w);
                let rect = Rect::new(x, y, bw, CONTROL);
                let focused = self.hit(rect, Target::Button { action: action.clone() });
                let (fill, fg) = if *primary { (t.accent, t.on_accent) } else { (t.control, t.text) };
                let border = match (focused, primary) {
                    (true, _) => t.text,
                    (false, true) => t.accent,
                    (false, false) => t.edge,
                };
                self.scene.ops.push(Op::Panel { rect, radius: CONTROL_RADIUS, border, fill });
                if focused {
                    // A second line, so focus shows without relying on colour.
                    let rect = rect.inset(1);
                    self.scene.ops.push(Op::Panel { rect, radius: CONTROL_RADIUS - 1, border, fill: CLEAR });
                }
                self.line(x + (bw - text) / 2, y + 8, Style::STRONG, fg, &label);
                CONTROL
            }
            Node::Canvas { width, height, background, shapes, action } => {
                // Too wide a picture is scaled down to fit.
                let scale = if *width > w { (w, *width) } else { (1, 1) };
                let s = |v: i32| (v.clamp(-10_000, 10_000) as i64 * scale.0 as i64 / scale.1 as i64) as i32;
                let rect = Rect::new(x, y, s(*width).max(1), s(*height).max(1));
                if !action.is_null() {
                    self.hit(rect, Target::Canvas { action: action.clone(), scale: (scale.1, scale.0) });
                }
                let fill = t.color(background).unwrap_or(t.bg);
                let mut ops = Vec::with_capacity(shapes.len() + 1);
                ops.push(Op::Panel { rect: Rect::new(0, 0, rect.w, rect.h), radius: 8, border: fill, fill });
                for shape in shapes {
                    let color = t.color(&shape.color).unwrap_or(t.text);
                    if let Some([x, y, w, h]) = shape.rect {
                        // Scale the edges, so that neighbours still touch.
                        let end = (s(x.saturating_add(w)), s(y.saturating_add(h)));
                        let rect = Rect::new(s(x), s(y), (end.0 - s(x)).max(0), (end.1 - s(y)).max(0));
                        ops.push(match s(shape.radius) {
                            ..=0 => Op::Fill { rect, color },
                            radius => Op::Panel { rect, radius: radius.min(200), border: color, fill: color },
                        });
                    }
                    if let Some([x, y, r]) = shape.circle {
                        let r = s(r).clamp(0, 2000);
                        let rect = Rect::new(s(x) - r, s(y) - r, 2 * r, 2 * r);
                        ops.push(Op::Panel { rect, radius: r, border: color, fill: color });
                    }
                    if let Some([x1, y1, x2, y2]) = shape.line {
                        let width = s(shape.width.clamp(1, 200)).max(1);
                        ops.push(Op::Line { from: (s(x1), s(y1)), to: (s(x2), s(y2)), width, color });
                    }
                    if let Some(text) = &shape.text {
                        // A few fixed sizes, so that the glyph cache stays small.
                        let wanted = if shape.size > 0 { s(shape.size) } else { 15 };
                        let size = [13u8, 15, 20, 28, 40, 64].into_iter().min_by_key(|z| (*z as i32 - wanted).abs()).unwrap_or(15);
                        let font = if size >= 20 { Font::Semibold } else { Font::Regular };
                        let style = Style { font, size };
                        let (w, h) = (self.fonts.width(style, text), style.line_height());
                        let (mut x, mut y) = (s(shape.at[0]), s(shape.at[1]));
                        if shape.center {
                            (x, y) = (x - w / 2, y - h / 2);
                        }
                        ops.push(Op::Text { rect: Rect::new(x, y, w, h), style, color, text: text.clone() });
                    }
                }
                self.scene.ops.push(Op::Group { rect, ops });
                rect.h
            }
            Node::Files => {
                let rows: Vec<_> = self
                    .data
                    .files()
                    .into_iter()
                    .map(|f| (f.path, String::new(), format!("{} B", f.bytes), Tone::Normal))
                    .collect();
                self.rows(&rows, "No files yet.", x, y, w)
            }
            Node::Timers => {
                let rows: Vec<_> = self
                    .data
                    .timers()
                    .into_iter()
                    .map(|t| (t.label, String::new(), clock(t.secs_left), Tone::Accent))
                    .collect();
                self.rows(&rows, "No timers running.", x, y, w)
            }
            Node::File { path } => match self.data.file(path) {
                Some(text) => self.para(x, y, w, Style::BODY, t.text, &text),
                None => self.para(x, y, w, Style::BODY, t.muted, &format!("{path} doesn't exist yet.")),
            },
        }
    }
}

fn clock(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}
