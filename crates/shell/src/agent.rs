//! The agent's own layer, always on top: the pill you talk to, what it just
//! said, and the conversation that the pill grows into. Only this is glass.
use crate::{ease::Ease, Page};
use alloc::{string::String, vec::Vec};
use core::ops::Range;
use fos_harness::{Chat, ChatItem, Did, State};
use fos_ui::{breaks, see_through, span, stops, unfocus, wrap, Canvas, Fonts, Rect, Selection, Style, Theme, REACH};

const PILL: i32 = 54;
const PILL_W: i32 = 440;
const OPEN_W: i32 = 640;
const BOTTOM: i32 = 20;
const RADIUS: i32 = 27;
const CHIP: i32 = 30;
/// Space the pill takes at the bottom of the screen.
pub const FOOT: i32 = PILL + 2 * BOTTOM + 6;
pub const PACE: i64 = 70;
const FADE: i64 = 110;
/// How long the hint stays before the pill makes room for a game.
const HINT_MS: u64 = 3000;
/// How the f in the pill opens into a ring, and comes back.
const ORBIT_MS: i64 = 130;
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
    /// What it's saying while its answer is still coming.
    saying: Option<ChatItem>,
    /// What the person asked for, to show until the agent says something.
    asked: Option<ChatItem>,
    /// The last thing in the conversation when we last looked.
    seen: Option<ChatItem>,
    angle: i32,
    working: bool,
    /// How far the f has opened into a ring, up to 256.
    orbit: Ease,
    /// How far the round button has turned into one that sends, up to 256.
    sends: Ease,
    /// Since when keys have gone to a game.
    playing_ms: u64,
    /// What the bubble shows, or last showed while it fades.
    words: Words,
    /// What can be pressed in the bubble.
    offers: Vec<(Rect, Offer)>,
    /// Each line of the prompt on screen: its y, the places where the caret can
    /// go with their x, and which part of the prompt it is.
    lines: Vec<Line>,
    /// Where a request can be undone, and which one that is.
    undo: Vec<(Rect, u64)>,
    panel: Rect,
    bubble_at: Rect,
    /// The page dimmed and out of focus, for behind an open conversation.
    far: Vec<u32>,
    glass: Glass,
    /// The conversation, broken into lines this wide.
    told: Vec<Told>,
    told_w: i32,
    /// What was last drawn on the glass above the pill.
    above: Above,
}

/// The empty glass as it was last drawn, with all it depends on. It takes the
/// longest to draw, and mostly only what is on it changes.
#[derive(Default)]
struct Glass {
    covers: Rect,
    panel: Rect,
    opened: i32,
    bubble: Option<Bubble>,
    /// Empty while it moves, since it would never be used.
    px: Vec<u32>,
}

#[derive(Clone, PartialEq)]
struct Bubble {
    at: Rect,
    visible: u32,
    words: Words,
    offers: Vec<(Rect, Offer)>,
    undo: Option<Rect>,
}

/// What it said, and below that what the tour says.
#[derive(Clone, Default, PartialEq)]
struct Words {
    said: Vec<String>,
    color: u32,
    /// The request that it was said in, if that can be undone.
    undo: Option<u64>,
    hint: Vec<String>,
}

impl Words {
    fn height(&self) -> i32 {
        let gap = if self.said.is_empty() || self.hint.is_empty() { 0 } else { 10 };
        (self.said.len() + self.hint.len()) as i32 * Style::BODY.line_height() + gap
    }
}

/// Something to press in the bubble.
#[derive(Clone, Debug, PartialEq)]
pub enum Offer {
    /// Put this in the prompt.
    Try(String),
    EndTour,
    /// Of a demo: go on to the tour, open an address, and read more.
    Start,
    Link(&'static str, &'static str),
    About,
}

impl Offer {
    fn label(&self) -> &str {
        match self {
            Offer::Try(text) => text,
            Offer::EndTour => "Skip the tour",
            Offer::Start => "Start",
            Offer::Link(label, _) => label,
            Offer::About => "About this demo",
        }
    }
    /// The one that leads on stands out.
    fn stands_out(&self) -> bool {
        matches!(self, Offer::Try(_) | Offer::Start)
    }
}

struct Told {
    item: ChatItem,
    lines: Vec<String>,
    /// The width of the longest line.
    w: i32,
    /// What the request changed, below the last thing said in it.
    did: Option<Changes>,
}

struct Changes {
    did: Did,
    /// The request, if it can be undone.
    undo: Option<u64>,
    undone: bool,
    lines: Vec<String>,
    w: i32,
}

#[derive(Default, PartialEq)]
struct Above {
    scroll: i32,
    foot: i32,
    head: i32,
    chat_h: i32,
    chips: Vec<(Rect, Page, String)>,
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
    /// The same button, while there is something to send.
    Send,
    /// The conversation itself.
    Talk,
    Page(Page),
    /// Undo what this request changed.
    Undo(u64),
    Offer(Offer),
}

/// What the pill shows.
pub struct Talk<'a> {
    /// How much a phone's keyboard covers at the bottom, now and once it has moved.
    pub covered: (i32, i32),
    pub prompt: &'a str,
    pub marked: Selection,
    pub notice: Option<&'a str>,
    pub active: bool,
    /// Whether the blinking caret is there right now.
    pub caret: bool,
    pub playing: bool,
    pub page: &'a Page,
    /// What the tour says, and what can be pressed below that.
    pub hint: Option<(String, Vec<Offer>)>,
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
            saying: None,
            asked: None,
            seen: state.chat.back().cloned(),
            // Lit from the top left, like everything else.
            angle: 0xa000,
            working: false,
            orbit: Ease::default(),
            sends: Ease::default(),
            playing_ms: 0,
            words: Words::default(),
            offers: Vec::new(),
            lines: Vec::new(),
            undo: Vec::new(),
            panel: Rect::default(),
            bubble_at: Rect::default(),
            far: Vec::new(),
            glass: Glass::default(),
            told: Vec::new(),
            told_w: 0,
            above: Above::default(),
        }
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

    /// The person went on, so only a problem still has to be read.
    pub fn read(&mut self) {
        if self.said_ms != u64::MAX {
            self.said_ms = 0;
        }
    }

    /// What it's saying now, if it hasn't finished.
    pub fn hear(&mut self, saying: Option<&str>) {
        if saying != self.saying.as_ref().map(|s| s.text.as_str()) {
            self.asked = None;
            self.saying = saying.map(|text| ChatItem { from: Chat::Agent, text: text.into(), at: 0, turn: None });
        }
    }

    /// Notice what was just said.
    pub fn listen(&mut self, state: &State) {
        let last = state.chat.back();
        if last == self.seen.as_ref() {
            return;
        }
        self.seen = last.cloned();
        let Some(item) = last.filter(|i| i.from != Chat::User) else {
            self.asked = self.seen.clone();
            return self.hush();
        };
        self.asked = None;
        self.said_ms = match item.from {
            // A problem stays until you've done something about it.
            Chat::Error => u64::MAX,
            // Time to read it, and to think again about what it changed.
            _ => 4000 + 60 * item.text.len() as u64 + if undoable(state, item).is_some() { 4000 } else { 0 },
        };
        self.said = Some(item.clone());
    }

    /// Move on by `ms` milliseconds. True if this layer looks different now.
    pub fn step(&mut self, ms: u64, playing: bool) -> bool {
        let mut moved = self.w.step(ms, PACE / 3) | self.h.step(ms, PACE) | self.scroll.step(ms, crate::GLIDE_MS);
        moved |= self.bubble.step(ms, FADE) | self.opened.step(ms, PACE);
        moved |= self.orbit.step(ms, ORBIT_MS) | self.sends.step(ms, PACE);
        // The light keeps going round until the ring has closed.
        if self.working || self.orbit.get() > 0 {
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
        if let Some((_, turn)) = self.undo.iter().find(|(r, _)| r.contains(x, y)) {
            return Touch::Undo(*turn);
        }
        if self.open {
            if let Some((_, page, _)) = self.above.chips.iter().find(|(r, _, _)| r.contains(x, y)) {
                return Touch::Page(page.clone());
            }
        }
        if self.bubble.target() > 0 {
            if let Some((_, offer)) = self.offers.iter().find(|(r, _)| r.contains(x, y)) {
                return Touch::Offer(offer.clone());
            }
        }
        if self.bubble.target() > 0 && self.bubble_at.contains(x, y) {
            return Touch::Switch;
        }
        let p = self.panel;
        match () {
            _ if !p.contains(x, y) => Touch::Elsewhere,
            _ if has_button(p) && x >= p.x + p.w - PILL && y >= p.y + p.h - PILL => {
                if self.sends.target() > 0 { Touch::Send } else { Touch::Switch }
            }
            _ if self.prompt_at().iter().any(|r| r.contains(x, y)) => Touch::Prompt,
            _ => Touch::Talk,
        }
    }

    /// Where a click on the bubble fills the prompt.
    pub fn tries(&self) -> impl Iterator<Item = Rect> + '_ {
        let shown = self.offers.iter().filter(|_| self.bubble.target() > 0);
        shown.filter(|(_, o)| matches!(o, Offer::Try(_))).map(|(r, _)| *r)
    }

    /// Where a click is for the prompt, as it was last drawn.
    /// The second part is above the round button, next to the upper lines.
    pub fn prompt_at(&self) -> [Rect; 2] {
        let p = self.panel;
        let top = self.lines.first().map_or(p.y, |l| p.y.max(l.y - PILL / 2));
        let (h, side) = (p.y + p.h - top, if has_button(p) { PILL } else { 0 });
        [Rect::new(p.x, top, p.w - side, h), Rect::new(p.x + p.w - side, top, side, h - PILL)]
    }

    /// The parts of `r` that neither the pill nor the bubble is in front of.
    pub fn uncovered(&self, r: Rect) -> Vec<Rect> {
        let bubble = if self.bubble.target() > 0 { self.bubble_at } else { Rect::default() };
        around(r, self.panel).into_iter().flat_map(|part| around(part, bubble)).collect()
    }

    /// Whether it's what the pointer is on, and not the page.
    pub fn covers(&self, x: i32, y: i32) -> bool {
        self.panel.contains(x, y) || self.bubble.target() > 0 && self.bubble_at.contains(x, y)
    }

    /// The place in the prompt that is nearest to this one on screen.
    pub fn place(&self, x: i32, y: i32) -> usize {
        let line = self.lines.iter().rev().find(|l| y >= l.y).or(self.lines.first());
        line.map_or(usize::MAX, |l| nearest(&l.stops, x))
    }

    /// Draw what changed: the part `fresh` of `page`, and this layer over it.
    /// Returns what part of the screen that touched.
    pub fn draw(&mut self, state: &State, talk: &Talk, (page, fresh): (&[u32], Rect), c: &mut Canvas, fonts: &mut Fonts, t: &Theme) -> Rect {
        let full = c.size;
        let (bottom, bottom_then) = (full.h - talk.covered.0, full.h - talk.covered.1);
        let waiting = !state.turns.is_empty() && state.network.is_none();
        self.working = !state.turns.is_empty() && !waiting;
        self.orbit.aim(if self.working { 256 } else { 0 });
        self.sends.aim(if talk.prompt.trim().is_empty() { 0 } else { 256 });

        // How large everything should be.
        let open_w = OPEN_W.min(full.w - 32);
        // The hint, unless there is something more important to say.
        let hint = talk.hint.as_ref().filter(|_| !self.open && state.turns.is_empty() && talk.notice.is_none());
        let small = talk.playing && hint.is_none() && talk.prompt.is_empty() && self.playing_ms >= HINT_MS && !self.working && !self.open;
        let w = if self.open { open_w } else { PILL_W.min(full.w - 32) };
        let body = Style::BODY;
        let mut lines = breaks(fonts, body, talk.prompt, w - 2 * PILL - 4);
        // Show the last lines, unless the caret is before those.
        let caret = lines.iter().rposition(|l| l.start <= talk.marked.caret).unwrap_or(0);
        lines.drain(..caret.min(lines.len().saturating_sub(6)));
        lines.truncate(6);
        let foot = PILL + (lines.len() as i32 - 1) * body.line_height();
        let talking = self.opened.get() > 0 || self.open;
        let mut chips = if talking { self.chips_for(state, talk.page, open_w - 32, fonts) } else { Vec::new() };
        let head = chips.last().map_or(0, |(r, _, _)| r.y + CHIP + 26);
        let mut chat_h = 0;
        if talking {
            let most = (bottom_then - 2 * BOTTOM - 24 - head - foot).max(60);
            let news = self.listen_again(state, open_w - 40, fonts);
            if news {
                self.above = Above::default();
            }
            let total = self.chat(None, (0, 0), fonts, t, &mut Vec::new());
            chat_h = total.min(most);
            self.scroll.clamp(0, total - chat_h);
        }
        self.w.aim(if small { PILL } else { w });
        self.h.aim(if self.open { head + chat_h + foot } else { foot });
        if self.panel.w == 0 {
            // Nothing to move from yet.
            (self.w, self.h) = (Ease::rest(self.w.target()), Ease::rest(self.h.target()));
        }
        // The screen can get narrower at once, as when someone turns a phone.
        self.w.clamp(0, (full.w - 32).max(PILL));
        let panel = Rect::new((full.w - self.w.get()) / 2, bottom - BOTTOM - self.h.get(), self.w.get(), self.h.get());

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
        let most = 480.min(full.w - 72);
        if state.turns.is_empty() {
            self.asked = None;
        }
        let said = self.saying.as_ref().or(self.said.as_ref().filter(|_| self.said_ms > 0)).or(self.asked.as_ref());
        let (text, color) = match (talk.notice, said) {
            (Some(n), _) => (Some(n), t.warn),
            (_, Some(item)) => {
                let color = match item.from {
                    Chat::Error => t.bad,
                    Chat::User => t.muted,
                    _ => t.text,
                };
                (Some(item.text.as_str()), color)
            }
            _ => (None, t.text),
        };
        let turn = said.filter(|_| talk.notice.is_none()).and_then(|item| undoable(state, item));
        let shown = !self.open && (text.is_some() || hint.is_some());
        self.bubble.aim(if shown { 256 } else { 0 });
        // Undo sits beside what was said.
        let undo_w = undo_width(fonts);
        // While it fades, it keeps what it had.
        if shown {
            let mut said = text.map_or(Vec::new(), |n| wrap(fonts, body, n, most - turn.map_or(0, |_| undo_w + 6)));
            if said.len() > 5 {
                said.truncate(5);
                said[4].push('…');
            }
            self.words = Words { said, color, undo: turn, hint: hint.map_or(Vec::new(), |(h, _)| wrap(fonts, body, h, most)) };
            self.offers = hint.iter().flat_map(|(_, offers)| offers).map(|o| (Rect::default(), o.clone())).collect();
        }
        let words = self.words.clone();
        // Side by side, or below each other where that doesn't fit.
        let (mut wide, mut x, mut y) = (0, 0, words.height() + if words.hint.is_empty() { 0 } else { 10 });
        for (r, offer) in &mut self.offers {
            let w = (fonts.width(body, offer.label()) + 26).min(most);
            if x > 0 && x + w > most {
                (x, y) = (0, y + CHIP + 6);
            }
            *r = Rect::new(x, y, w, CHIP);
            x += w + 6;
            wide = wide.max(x - 6);
        }
        let mut widest = |lines: &[String]| lines.iter().map(|l| fonts.width(body, l)).max().unwrap_or(0);
        let (said_w, hint_w) = (widest(&words.said), widest(&words.hint));
        let bubble_w = (said_w + words.undo.map_or(0, |_| undo_w + 6)).max(hint_w).max(wide) + 36;
        let bubble_h = self.offers.last().map_or(words.height(), |(r, _)| r.y + CHIP + 4) + 20;
        let rise = 12 - (256 - self.bubble.get()) * 10 / 256;
        self.bubble_at = Rect::new((full.w - bubble_w) / 2, bottom - BOTTOM - foot - rise - bubble_h, bubble_w, bubble_h);
        let visible = self.bubble.get() as u32;
        for (r, _) in &mut self.offers {
            (r.x, r.y) = (r.x + self.bubble_at.x + 18, r.y + self.bubble_at.y + 10);
        }
        let b = self.bubble_at;
        let said_h = words.said.len() as i32 * body.line_height();
        let undo = words.undo.map(|_| Rect::new(b.x + b.w - undo_w - 9, b.y + 10 + (said_h - UNDO_H) / 2, undo_w, UNDO_H));
        self.undo = undo.zip(words.undo).filter(|_| shown).into_iter().collect();
        // What fades keeps its lines, and those may be from when the screen was wider.
        let fits = shown || b.w <= full.w;
        let bubble = (visible > 0 && words != Words::default() && fits).then(|| Bubble { at: self.bubble_at, visible, words, offers: self.offers.clone(), undo });

        // Everything keeps its distance to the bottom while the panel grows.
        let (left, top) = ((full.w - open_w) / 2, bottom - BOTTOM - foot - chat_h - head);
        for (r, _, _) in &mut chips {
            (r.x, r.y) = (r.x + left + 16, r.y + top + 16);
        }

        // Clipping hides what sticks out, so the tests look for it here, at any size.
        let inside = |r: &Rect, of: &Rect| r.x >= of.x && r.x + r.w <= of.x + of.w;
        debug_assert!(inside(&panel, &full), "the pill sticks out: {panel:?}");
        if let Some(b) = &bubble {
            debug_assert!(inside(&b.at, &full), "the bubble sticks out: {:?}", b.at);
            debug_assert!(b.offers.iter().map(|(r, _)| r).chain(&b.undo).all(|r| inside(r, &b.at)), "a button sticks out of the bubble");
        }
        debug_assert!(chips.iter().all(|(r, _, _)| inside(r, &full.inset(16))), "a page's name sticks out: {chips:?}");

        // Which part of the page behind this layer looks different.
        let opened = self.opened.get();
        let mut dirty = fresh;
        if !talking {
            self.far.clear();
        } else if self.far.len() != page.len() {
            self.far.resize(page.len(), 0);
            unfocus(page, full, full, &mut self.far, t);
        } else if !fresh.is_empty() {
            dirty = unfocus(page, full, fresh, &mut self.far, t);
        }
        if opened != self.glass.opened {
            dirty = full;
        }

        // Shadows fall a little further down.
        let covers = bubble.iter().fold(reach(panel), |all, b| all.around(&reach(b.at))).intersect(&full);
        let old = &self.glass;
        let same = (old.covers, old.panel, &old.bubble) == (covers, panel, &bubble);
        let keep = same && !old.px.is_empty() && dirty.intersect(&covers).is_empty();
        if !keep {
            dirty = dirty.around(&covers).around(&old.covers).intersect(&full);
        }
        self.behind(page, dirty, c);
        if !keep {
            c.clipped(dirty, |c| {
                bubble.iter().for_each(|b| draw_bubble(b, c, fonts, t));
                c.glass(panel, RADIUS, t);
            });
            let px = if same { c.read(covers) } else { Vec::new() };
            self.glass = Glass { covers, panel, opened, bubble, px };
        }

        // On kept glass, only what is new has to be drawn.
        let above = Above { scroll: self.scroll.get(), foot, head, chat_h, chips: if talking { chips } else { Vec::new() } };
        let pill = Rect { y: panel.y + panel.h - foot, h: foot, ..panel };
        // While the panel still grows, its lowest part can be taller than all of it.
        let on = if keep && above == self.above { pill } else { panel }.intersect(&panel).intersect(&full);
        self.above = above;
        let mut undo = Vec::new();
        c.clipped(on, |c| {
            if keep {
                for y in on.y..on.y + on.h {
                    let start = (y - covers.y) * covers.w + on.x - covers.x;
                    c.copy(on.x, y, &self.glass.px[start as usize..][..on.w as usize]);
                }
            }
            c.clipped(panel.inset(1), |c| {
                for (r, page, name) in &self.above.chips {
                    let on = page == talk.page;
                    c.panel(*r, CHIP / 2, t.edge, if on { see_through(t.text, 78) } else { t.control });
                    c.text(fonts, if on { Style::STRONG } else { body }, r.x + 13, r.y + 4, t.text, name);
                }
                if talking {
                    let seen = Rect::new(left, top + head, open_w, chat_h);
                    c.clipped(seen, |c| {
                        self.chat(Some(c), (left + 20, top + head + chat_h + self.scroll.get()), fonts, t, &mut undo);
                    });
                    // Only what can be seen can be pressed.
                    undo.iter_mut().for_each(|(r, _)| *r = r.intersect(&seen));
                }
            });
            self.draw_foot(panel, foot, talk, waiting, c, fonts, t);
        });
        if self.open {
            self.undo = undo;
        }
        self.panel = panel;
        dirty.around(&on)
    }

    /// The page, further out of focus and dimmer the more the conversation is open.
    fn behind(&self, page: &[u32], r: Rect, c: &mut Canvas) {
        let opened = self.opened.get() as u32;
        let width = c.size.w as usize;
        for y in r.y..r.y + r.h {
            let row = y as usize * width + r.x as usize..y as usize * width + (r.x + r.w) as usize;
            match opened {
                0 => c.copy(r.x, y, &page[row]),
                256 => c.copy(r.x, y, &self.far[row]),
                _ => c.fade(r.x, y, &page[row.clone()], &self.far[row], opened),
            }
        }
    }

    /// Break what is new in the conversation into lines. True if anything changed.
    fn listen_again(&mut self, state: &State, w: i32, fonts: &mut Fonts) -> bool {
        // What a request changed goes below the last thing said in it.
        let mut items: Vec<(&ChatItem, Option<&Did>)> = Vec::new();
        let mut listed = Vec::new();
        for item in state.chat.iter().chain(&self.saying).rev() {
            let turn = item.turn.filter(|t| !listed.contains(t));
            listed.extend(turn);
            items.push((item, turn.and_then(|t| state.did(t)).filter(|d| !d.what.is_empty())));
        }
        items.reverse();
        let undone = |item: &ChatItem| item.turn.is_some_and(|t| state.undone(t));
        let same = |o: &Told, (item, did): &(&ChatItem, Option<&Did>)| {
            let old = o.did.as_ref().map(|d| (&d.did, d.undo, d.undone));
            o.item == **item && old == did.map(|d| (d, undoable(state, item), undone(item)))
        };
        if self.told_w == w && self.told.len() == items.len() && self.told.iter().zip(&items).all(|(o, i)| same(o, i)) {
            return false;
        }
        let body = Style::BODY;
        let tell = |(item, did): &(&ChatItem, Option<&Did>)| {
            let lines = wrap(fonts, body, &item.text, if item.from == Chat::User { w * 3 / 4 - 28 } else { w });
            let widest = lines.iter().map(|l| fonts.width(body, l)).max().unwrap_or(0);
            let did = did.map(|d| changes(d, undoable(state, item), undone(item), w, fonts));
            Told { item: (*item).clone(), lines, w: widest, did }
        };
        // While an answer is coming, only its last lines are new.
        let mut told = core::mem::take(&mut self.told);
        let same = told.iter().zip(&items).take_while(|(o, i)| self.told_w == w && same(o, i)).count();
        told.truncate(same);
        told.extend(items.iter().skip(same).map(tell));
        self.told = told;
        self.told_w = w;
        true
    }

    /// The conversation, from its end at `end` upwards. Without a canvas it only
    /// measures. Returns the height, and in `undo` where a request can be undone.
    fn chat(&self, mut c: Option<&mut Canvas>, (x, end): (i32, i32), fonts: &mut Fonts, t: &Theme, undo: &mut Vec<(Rect, u64)>) -> i32 {
        let body = Style::BODY;
        let line_h = body.line_height();
        let mut y = end - 4;
        for Told { item, lines, w, did } in self.told.iter().rev() {
            if let Some(did) = did {
                let small = Style::CAPTION;
                y -= (did.lines.len() as i32 * small.line_height()).max(UNDO_H);
                if let Some(c) = &mut c {
                    c.rounded(Rect::new(x, y + 9, 7, 7), 4, t.muted);
                    for (i, l) in did.lines.iter().enumerate() {
                        c.text(fonts, small, x + 16, y + 3 + i as i32 * small.line_height(), t.muted, l);
                    }
                    if let Some(turn) = did.undo {
                        let r = Rect::new(x + 16 + did.w + 10, y, undo_width(fonts), UNDO_H);
                        draw_undo(r, c, fonts, t);
                        undo.push((r, turn));
                    }
                }
                y -= 8;
            }
            let h = lines.len() as i32 * line_h;
            let mut left = x;
            let color = if item.from == Chat::Error { t.bad } else { t.text };
            if item.from == Chat::User {
                y -= 8;
                left = x + self.told_w - w - 14;
                if let Some(c) = &mut c {
                    c.rounded(Rect::new(left - 14, y - h - 8, w + 28, h + 16), 18, t.control);
                }
            }
            y -= h;
            if let Some(c) = &mut c {
                for (i, l) in lines.iter().enumerate() {
                    let at = y + i as i32 * line_h;
                    if c.shows(&Rect::new(left, at, *w, line_h).inset(-body.line_height())) {
                        c.text(fonts, body, left, at, color, l);
                    }
                }
            }
            if item.from == Chat::User {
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
        if self.told.is_empty() {
            y -= line_h + 14;
            if let Some(c) = &mut c {
                c.text(fonts, body, x, y + 7, t.muted, "Nothing yet. Ask for a screen, a game, or anything else.");
            }
        }
        end - y
    }

    /// The mark, what's being typed, and the button.
    #[allow(clippy::too_many_arguments)]
    fn draw_foot(&self, p: Rect, foot: i32, talk: &Talk, waiting: bool, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let (top, middle) = (p.y + p.h - foot, p.y + p.h - PILL / 2);
        let open = self.orbit.get();
        c.mark((p.x + PILL / 2, middle), self.angle, open, t);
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
            if let Some((y, x)) = caret.filter(|_| talk.active && talk.caret) {
                c.fill(Rect::new(x + 1, y + 1, 2, 18), t.text);
            }
        });
        if has_button(p) {
            let (x, y) = (p.x + p.w - PILL / 2, middle);
            c.rounded(Rect::new(x - 17, y - 17, 34, 34), 17, t.control);
            let sends = self.sends.get();
            let r = 17 * sends / 256;
            c.rounded(Rect::new(x - r, y - r, 2 * r, 2 * r), r, t.text);
            if sends >= 128 {
                // An arrow up.
                c.line((x, y - 6), (x, y + 7), 2, t.bg);
                c.line((x - 5, y - 1), (x, y - 6), 2, t.bg);
                c.line((x, y - 6), (x + 5, y - 1), 2, t.bg);
            } else if self.open {
                c.line((x - 5, y - 3), (x, y + 3), 2, t.text);
                c.line((x, y + 3), (x + 5, y - 3), 2, t.text);
            } else {
                // A speech bubble, with what was said in it.
                c.rounded(Rect::new(x - 8, y - 7, 17, 12), 4, t.text);
                (0..4).for_each(|i| c.fill(Rect::new(x - 4, y + 5 + i, 4 - i, 1), t.text));
                c.fill(Rect::new(x - 5, y - 4, 11, 2), t.bg);
                c.fill(Rect::new(x - 5, y, 7, 2), t.bg);
            }
        }
    }

    /// Every page there is, in rows, starting at 0, 0.
    fn chips_for(&self, state: &State, page: &Page, w: i32, fonts: &mut Fonts) -> Vec<(Rect, Page, String)> {
        let mut pages: Vec<Page> = [Page::Home, Page::Files, Page::History].into();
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
                Page::History => "History".into(),
                Page::Help => "Help".into(),
                Page::About => "About this demo".into(),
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

const UNDO: &str = "Undo";
const UNDO_H: i32 = 24;

fn undo_width(fonts: &mut Fonts) -> i32 {
    fonts.width(Style::CAPTION, UNDO) + 24
}

fn draw_undo(r: Rect, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
    c.panel(r, UNDO_H / 2, t.edge, t.control);
    c.text(fonts, Style::CAPTION, r.x + 12, r.y + 3, t.text, UNDO);
}

/// The request that this was said in, if it can be undone.
fn undoable(state: &State, item: &ChatItem) -> Option<u64> {
    item.turn.filter(|t| state.undoable(*t))
}

/// What a request changed, as a sentence in lines, with space for the button.
fn changes(did: &Did, undo: Option<u64>, undone: bool, w: i32, fonts: &mut Fonts) -> Changes {
    let mut words = did.what.join(", ");
    if let Some(first) = words.get(..1).map(str::to_ascii_uppercase) {
        words.replace_range(..1, &first);
    }
    if undone {
        words.insert_str(0, "Undone: ");
    }
    let w = w - undo_width(fonts) - 28;
    let lines = wrap(fonts, Style::CAPTION, &words, w);
    let w = lines.iter().map(|l| fonts.width(Style::CAPTION, l)).max().unwrap_or(0);
    Changes { did: did.clone(), undo, undone, lines, w }
}

/// What is left of `r` above, below and on both sides of `hole`.
fn around(r: Rect, hole: Rect) -> Vec<Rect> {
    let h = r.intersect(&hole);
    if h.is_empty() {
        return Vec::from([r]);
    }
    let (right, bottom) = (h.x + h.w, h.y + h.h);
    let mut parts = Vec::from([
        Rect { h: h.y - r.y, ..r },
        Rect { y: bottom, h: r.y + r.h - bottom, ..r },
        Rect { x: r.x, w: h.x - r.x, ..h },
        Rect { x: right, w: r.x + r.w - right, ..h },
    ]);
    parts.retain(|p| !p.is_empty());
    parts
}

/// A pill that made room for a game has no round button.
fn has_button(p: Rect) -> bool {
    p.w > PILL * 3
}

/// The place whose x is nearest to this one.
pub fn nearest(stops: &[(usize, i32)], x: i32) -> usize {
    stops.iter().min_by_key(|(_, at)| (at - x).abs()).map_or(0, |(place, _)| *place)
}

/// Where a piece of glass and its shadow are.
fn reach(r: Rect) -> Rect {
    Rect { h: r.h + 2 * REACH + 12, ..r.inset(-REACH) }
}

fn draw_bubble(b: &Bubble, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
    let area = reach(b.at).intersect(&c.size);
    let before = if b.visible < 256 { c.read(area) } else { Vec::new() };
    c.glass(b.at, 20, t);
    let line_h = Style::BODY.line_height();
    let Words { said, color, hint, .. } = &b.words;
    for (i, l) in said.iter().enumerate() {
        c.text(fonts, Style::BODY, b.at.x + 18, b.at.y + 10 + i as i32 * line_h, *color, l);
    }
    let below = b.at.y + 10 + b.words.height() - hint.len() as i32 * line_h;
    for (i, l) in hint.iter().enumerate() {
        c.text(fonts, Style::BODY, b.at.x + 18, below + i as i32 * line_h, t.text, l);
    }
    for (r, offer) in &b.offers {
        let ask = offer.stands_out();
        if ask {
            c.panel(*r, CHIP / 2, t.edge, t.control);
        }
        // On its own, what isn't in a shape lines up with the words.
        let x = if ask || r.x > b.at.x + 18 { r.x + 13 } else { r.x };
        c.text(fonts, Style::BODY, x, r.y + 4, if ask { t.text } else { t.muted }, offer.label());
        if matches!(offer, Offer::Link(..)) {
            c.fill(Rect::new(x, r.y + 24, fonts.width(Style::BODY, offer.label()), 1), t.muted);
        }
    }
    if let Some(r) = b.undo {
        draw_undo(r, c, fonts, t);
    }
    if b.visible < 256 {
        let after = c.read(area);
        for (i, (old, new)) in before.chunks(area.w as usize).zip(after.chunks(area.w as usize)).enumerate() {
            c.fade(area.x, area.y + i as i32, old, new, b.visible);
        }
    }
}
