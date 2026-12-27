//! The agent's own layer, always on top: the pill you talk to, what it just
//! said, and the conversation that the pill grows into. Only this is glass.
use crate::{ease::Ease, Page};
use alloc::{string::String, vec::Vec};
use core::ops::Range;
use fos_harness::{Chat, ChatItem, State};
use fos_ui::{breaks, see_through, span, stops, wrap, Blur, Canvas, Fonts, Rect, Selection, Style, Theme, REACH};

const PILL: i32 = 54;
const PILL_W: i32 = 440;
const OPEN_W: i32 = 640;
const BOTTOM: i32 = 20;
const RADIUS: i32 = 27;
const CHIP: i32 = 30;
/// Space the pill takes at the bottom of the screen.
pub const FOOT: i32 = PILL + 2 * BOTTOM + 6;
const PACE: i64 = 70;
const FADE: i64 = 110;
/// How long the hint stays before the pill makes room for a game.
const HINT_MS: u64 = 3000;
/// The ring's light goes round once in this time.
const TURN_MS: u64 = 1600;

pub struct Agent {
    open: bool,
    /// How far the conversation is open, up to 256.
    pub opened: Ease,
    w: Ease,
    h: Ease,
    pub scroll: Ease,
    /// What it just said, for how many more milliseconds, and how visible that is.
    said: Option<ChatItem>,
    said_ms: u64,
    bubble: Ease,
    /// The last thing in the conversation when we last looked.
    seen: Option<ChatItem>,
    angle: i32,
    working: bool,
    /// Since when keys have gone to a game.
    playing_ms: u64,
    chips: Vec<(Rect, Page)>,
    /// Each line of the prompt on screen: its y, the places where the caret can
    /// go with their x, and which part of the prompt it is.
    lines: Vec<Line>,
    panel: Rect,
    bubble_at: Rect,
    /// What this layer covered when it was last drawn.
    covered: Rect,
    /// The page dimmed and out of focus, for behind an open conversation.
    pub far: Option<Blur>,
}

struct Line {
    y: i32,
    stops: Vec<(usize, i32)>,
    part: Range<usize>,
}

/// What a click on this layer means.
pub enum Touch {
    Elsewhere,
    /// The text of the pill.
    Prompt,
    /// What opens the conversation, and closes it again.
    Switch,
    /// The conversation itself.
    Talk,
    Page(Page),
}

/// What the pill shows.
pub struct Talk<'a> {
    pub prompt: &'a str,
    pub marked: Selection,
    pub notice: Option<&'a str>,
    pub active: bool,
    pub playing: bool,
    pub page: &'a Page,
}

impl Agent {
    pub fn new(state: &State) -> Agent {
        Agent {
            open: false,
            opened: Ease::default(),
            w: Ease::rest(PILL_W),
            h: Ease::rest(PILL),
            scroll: Ease::default(),
            said: None,
            said_ms: 0,
            bubble: Ease::default(),
            seen: state.chat.back().cloned(),
            // Lit from the top left, like everything else.
            angle: 0xa000,
            working: false,
            playing_ms: 0,
            chips: Vec::new(),
            lines: Vec::new(),
            panel: Rect::default(),
            bubble_at: Rect::default(),
            covered: Rect::default(),
            far: None,
        }
    }

    /// The page under this layer is new everywhere.
    pub fn everywhere(&mut self) {
        self.covered = Rect::new(0, 0, i32::MAX, i32::MAX);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.opened.aim(if open { 256 } else { 0 });
        if open {
            self.scroll = Ease::default();
            self.hush();
        }
    }

    pub fn hush(&mut self) {
        self.said_ms = 0;
    }

    /// Notice what was just said.
    pub fn listen(&mut self, state: &State) {
        let last = state.chat.back();
        if last == self.seen.as_ref() {
            return;
        }
        self.seen = last.cloned();
        let Some(item) = last.filter(|i| i.from != Chat::User) else { return self.hush() };
        self.said_ms = match item.from {
            // A problem stays until you've done something about it.
            Chat::Error => u64::MAX,
            _ => 4000 + 60 * item.text.len() as u64,
        };
        self.said = Some(item.clone());
    }

    /// Move on by `ms` milliseconds. True if this layer looks different now.
    pub fn step(&mut self, ms: u64, playing: bool) -> bool {
        let mut moved = self.w.step(ms, PACE / 3) | self.h.step(ms, PACE) | self.scroll.step(ms, crate::GLIDE_MS);
        moved |= self.bubble.step(ms, FADE);
        if self.opened.step(ms, PACE) {
            // The whole page goes in or out of focus.
            self.everywhere();
            moved = true;
        }
        if self.working {
            self.angle = (self.angle + (ms * 65536 / TURN_MS) as i32) & 0xffff;
            moved = true;
        }
        if self.said_ms > 0 && self.said_ms != u64::MAX {
            self.said_ms = self.said_ms.saturating_sub(ms);
            moved |= self.said_ms == 0;
        }
        let before = self.playing_ms;
        self.playing_ms = if playing { before.saturating_add(ms) } else { 0 };
        moved | (before < HINT_MS && self.playing_ms >= HINT_MS)
    }

    pub fn click(&self, x: i32, y: i32) -> Touch {
        if self.open {
            if let Some((_, page)) = self.chips.iter().find(|(r, _)| r.contains(x, y)) {
                return Touch::Page(page.clone());
            }
        }
        if self.bubble.target() > 0 && self.bubble_at.contains(x, y) {
            return Touch::Switch;
        }
        let p = self.panel;
        match () {
            _ if !p.contains(x, y) => Touch::Elsewhere,
            _ if has_button(p) && x >= p.x + p.w - PILL && y >= p.y + p.h - PILL => Touch::Switch,
            _ if self.lines.first().is_none_or(|l| y >= l.y - PILL / 2) => Touch::Prompt,
            _ => Touch::Talk,
        }
    }

    /// The place in the prompt that is nearest to this one on screen.
    pub fn place(&self, x: i32, y: i32) -> usize {
        let line = self.lines.iter().rev().find(|l| y >= l.y).or(self.lines.first());
        line.map_or(usize::MAX, |l| nearest(&l.stops, x))
    }

    /// Put `page` back wherever this layer was, and draw it again. Returns what
    /// part of the screen that touched.
    pub fn draw(&mut self, state: &State, talk: &Talk, page: &[u32], c: &mut Canvas, fonts: &mut Fonts, t: &Theme) -> Rect {
        let full = c.size;
        let waiting = !state.turns.is_empty() && state.network.is_none();
        self.working = !state.turns.is_empty() && !waiting;

        // How large everything should be.
        let open_w = OPEN_W.min(full.w - 32);
        let small = talk.playing && talk.prompt.is_empty() && self.playing_ms >= HINT_MS && !self.working && !self.open;
        let w = if self.open { open_w } else { PILL_W.min(full.w - 32) };
        let body = Style::BODY;
        let mut lines = breaks(fonts, body, talk.prompt, w - 2 * PILL - 4);
        // Show the last lines, unless the caret is before those.
        let caret = lines.iter().rposition(|l| l.start <= talk.marked.caret).unwrap_or(0);
        lines.drain(..caret.min(lines.len().saturating_sub(6)));
        lines.truncate(6);
        let foot = PILL + (lines.len() as i32 - 1) * body.line_height();
        let talking = self.opened.get() > 0 || self.open;
        let chips = if talking { self.chips_for(state, talk.page, open_w - 32, fonts) } else { Vec::new() };
        let head = chips.last().map_or(0, |(r, _, _)| r.y + CHIP + 26);
        let mut chat_h = 0;
        if talking {
            let most = (full.h - 2 * BOTTOM - 24 - head - foot).max(60);
            let total = chat(state, None, (0, 0, open_w - 40), fonts, t);
            chat_h = total.min(most);
            self.scroll.clamp(0, total - chat_h);
        }
        self.w.aim(if small { PILL } else { w });
        self.h.aim(if self.open { head + chat_h + foot } else { foot });
        if self.panel.w == 0 {
            // Nothing to move from yet.
            (self.w, self.h) = (Ease::rest(self.w.target()), Ease::rest(self.h.target()));
        }
        let panel = Rect::new((full.w - self.w.get()) / 2, full.h - BOTTOM - self.h.get(), self.w.get(), self.h.get());

        let line = |(i, part): (usize, Range<usize>)| {
            let mut stops = stops(fonts, body, talk.prompt, part.clone());
            // Spaces at the end of a line can go on past its edge.
            let edge = w - 2 * PILL;
            stops.iter_mut().for_each(|(_, x)| *x = panel.x + PILL - 2 + (*x).min(edge));
            let y = panel.y + panel.h - foot + (PILL - body.line_height()) / 2 + i as i32 * body.line_height();
            Line { y, stops, part }
        };
        self.lines = lines.into_iter().enumerate().map(line).collect();

        // What it said, just above the pill.
        let mut words = Vec::new();
        let mut color = t.text;
        if let Some(n) = talk.notice {
            words = wrap(fonts, body, n, 480.min(full.w - 72));
            color = t.warn;
        } else if let Some(item) = &self.said {
            words = wrap(fonts, body, &item.text, 480.min(full.w - 72));
            color = if item.from == Chat::Error { t.bad } else { t.text };
        }
        if words.len() > 5 {
            words.truncate(5);
            words[4].push('…');
        }
        let shown = !self.open && (talk.notice.is_some() || self.said_ms > 0);
        self.bubble.aim(if shown { 256 } else { 0 });
        let bubble_w = words.iter().map(|l| fonts.width(body, l)).max().unwrap_or(0) + 36;
        let bubble_h = words.len() as i32 * body.line_height() + 20;
        let rise = 12 - (256 - self.bubble.get()) * 10 / 256;
        self.bubble_at = Rect::new((full.w - bubble_w) / 2, full.h - BOTTOM - foot - rise - bubble_h, bubble_w, bubble_h);

        // Shadows fall a little further down.
        let reach = |r: Rect| Rect { h: r.h + 2 * REACH + 12, ..r.inset(-REACH) };
        let mut covers = reach(panel);
        if self.bubble.get() > 0 {
            covers = covers.around(&reach(self.bubble_at));
        }
        let covers = covers.intersect(&full);
        let touched = covers.around(&self.covered.intersect(&full)).intersect(&full);
        self.covered = covers;
        self.behind(page, touched, c);

        c.clipped(touched, |c| {
            self.draw_bubble(&words, color, c, fonts, t);
            c.glass(panel, RADIUS, t);
            self.chips.clear();
            if talking {
                let left = (full.w - open_w) / 2;
                c.clipped(panel.inset(1), |c| {
                    // Everything keeps its distance to the bottom while the panel grows.
                    let top = full.h - BOTTOM - foot - chat_h - head;
                    for (r, page, name) in chips {
                        let r = Rect { x: r.x + left + 16, y: r.y + top + 16, ..r };
                        let on = page == *talk.page;
                        c.panel(r, CHIP / 2, t.edge, if on { see_through(t.text, 78) } else { t.control });
                        let style = if on { Style::STRONG } else { body };
                        c.text(fonts, style, r.x + 13, r.y + 4, t.text, &name);
                        self.chips.push((r, page));
                    }
                    c.clipped(Rect::new(left, top + head, open_w, chat_h), |c| {
                        let y = top + head + chat_h + self.scroll.get();
                        chat(state, Some(c), (left + 20, y, open_w - 40), fonts, t);
                    });
                });
            }
            self.draw_foot(panel, foot, talk, waiting, c, fonts, t);
        });
        self.panel = panel;
        touched
    }

    /// The page, further out of focus and dimmer the more the conversation is open.
    fn behind(&self, page: &[u32], r: Rect, c: &mut Canvas) {
        let opened = self.opened.get() as u32;
        let width = c.size.w as usize;
        let mut far = Vec::new();
        for y in r.y..r.y + r.h {
            let from = &page[y as usize * width + r.x as usize..][..r.w as usize];
            match self.far.as_ref().filter(|_| opened > 0) {
                Some(blur) => {
                    far.resize(from.len(), 0);
                    blur.row(r.x, y, &mut far);
                    if opened == 256 {
                        c.copy(r.x, y, &far);
                    } else {
                        c.fade(r.x, y, from, &far, opened);
                    }
                }
                None => c.copy(r.x, y, from),
            }
        }
    }

    fn draw_bubble(&self, words: &[String], color: u32, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let (r, visible) = (self.bubble_at, self.bubble.get() as u32);
        if visible == 0 || words.is_empty() {
            return;
        }
        let area = Rect { h: r.h + 2 * REACH + 12, ..r.inset(-REACH) }.intersect(&c.size);
        let before = c.read(area);
        c.glass(r, 20, t);
        for (i, l) in words.iter().enumerate() {
            c.text(fonts, Style::BODY, r.x + 18, r.y + 10 + i as i32 * Style::BODY.line_height(), color, l);
        }
        if visible < 256 {
            let after = c.read(area);
            for (i, (a, b)) in before.chunks(area.w as usize).zip(after.chunks(area.w as usize)).enumerate() {
                c.fade(area.x, area.y + i as i32, a, b, visible);
            }
        }
    }

    /// The ring, what's being typed, and the button.
    #[allow(clippy::too_many_arguments)]
    fn draw_foot(&self, p: Rect, foot: i32, talk: &Talk, waiting: bool, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let (top, middle) = (p.y + p.h - foot, p.y + p.h - PILL / 2);
        c.ring(p.x + PILL / 2, middle, if self.working { t.accent } else { t.text }, self.angle);
        let body = Style::BODY;
        let (x, y) = (p.x + PILL - 2, top + (PILL - body.line_height()) / 2);
        c.clipped(Rect::new(p.x, top, (p.w - PILL).max(0), foot), |c| {
            for l in &self.lines {
                if let Some((from, to)) = span(&l.stops, talk.marked.range()).filter(|_| talk.active) {
                    c.fill(Rect::new(from, l.y, to - from, body.line_height()), t.marked());
                }
                c.text(fonts, body, x, l.y, t.text, &talk.prompt[l.part.clone()]);
            }
            if talk.prompt.is_empty() {
                let hint = match () {
                    _ if talk.playing => "Press Esc to ask for something",
                    _ if waiting => "Waiting for the network",
                    _ if self.working => "Working…",
                    _ => "Ask for anything",
                };
                c.text(fonts, body, x + if talk.active { 5 } else { 0 }, y, t.muted, hint);
            }
            // Where a line wraps, the caret goes to the start of the next.
            let caret = self.lines.iter().rev().find_map(|l| Some((l.y, l.stops.iter().find(|s| s.0 == talk.marked.caret)?.1)));
            if let Some((y, x)) = caret.filter(|_| talk.active) {
                c.fill(Rect::new(x + 1, y + 1, 2, 18), t.text);
            }
        });
        if has_button(p) {
            let (x, y) = (p.x + p.w - PILL / 2, middle);
            c.rounded(Rect::new(x - 17, y - 17, 34, 34), 17, t.control);
            let tip = if self.open { 3 } else { -3 };
            c.line((x - 5, y - tip), (x, y + tip), 2, t.text);
            c.line((x, y + tip), (x + 5, y - tip), 2, t.text);
        }
    }

    /// Every page there is, in rows, starting at 0, 0.
    fn chips_for(&self, state: &State, page: &Page, w: i32, fonts: &mut Fonts) -> Vec<(Rect, Page, String)> {
        let mut pages: Vec<Page> = [Page::Home, Page::Files, Page::Events].into();
        pages.extend(state.views.keys().map(|v| Page::View(v.clone())));
        if !pages.contains(page) {
            pages.push(page.clone());
        }
        let (mut x, mut y) = (0, 0);
        let mut chips = Vec::new();
        for p in pages {
            let name: String = match &p {
                Page::Home => "Home".into(),
                Page::Files => "Files".into(),
                Page::Events => "Events".into(),
                Page::Help => "Help".into(),
                Page::Show(v) | Page::View(v) => v.chars().take(24).collect(),
            };
            let cw = fonts.width(Style::STRONG, &name) + 26;
            if x > 0 && x + cw > w {
                (x, y) = (0, y + CHIP + 6);
            }
            if y > 2 * (CHIP + 6) {
                break;
            }
            chips.push((Rect::new(x, y, cw, CHIP), p, name));
            x += cw + 6;
        }
        chips
    }
}

/// A pill that made room for a game has no round button.
fn has_button(p: Rect) -> bool {
    p.w > PILL * 3
}

/// The place whose x is nearest to this one.
pub fn nearest(stops: &[(usize, i32)], x: i32) -> usize {
    stops.iter().min_by_key(|(_, at)| (at - x).abs()).map_or(0, |(place, _)| *place)
}

/// The conversation, from its end at `y` upwards. Without a canvas it only
/// measures. Returns the height.
fn chat(state: &State, mut c: Option<&mut Canvas>, (x, end, w): (i32, i32, i32), fonts: &mut Fonts, t: &Theme) -> i32 {
    let body = Style::BODY;
    let line_h = body.line_height();
    let mut y = end - 4;
    for item in state.chat.iter().rev() {
        let mine = item.from == Chat::User;
        let lines = wrap(fonts, body, &item.text, if mine { w * 3 / 4 - 28 } else { w });
        let h = lines.len() as i32 * line_h;
        let mut left = x;
        let color = if item.from == Chat::Error { t.bad } else { t.text };
        if mine {
            y -= 8;
            let widest = lines.iter().map(|l| fonts.width(body, l)).max().unwrap_or(0);
            left = x + w - widest - 14;
            if let Some(c) = &mut c {
                c.rounded(Rect::new(left - 14, y - h - 8, widest + 28, h + 16), 18, t.control);
            }
        }
        y -= h;
        if let Some(c) = &mut c {
            for (i, l) in lines.iter().enumerate() {
                c.text(fonts, body, left, y + i as i32 * line_h, color, l);
            }
        }
        if mine {
            y -= 8;
        }
        if let Some(name) = match item.from {
            Chat::System => Some("System"),
            Chat::Error => Some("Problem"),
            _ => None,
        } {
            y -= Style::CAPTION.line_height();
            if let Some(c) = &mut c {
                c.text(fonts, Style::CAPTION, x, y, t.muted, name);
            }
        }
        y -= 14;
    }
    if state.chat.is_empty() {
        y -= line_h + 14;
        if let Some(c) = &mut c {
            c.text(fonts, body, x, y + 7, t.muted, "Nothing yet. Ask for a screen, a game, or anything else.");
        }
    }
    end - y
}
