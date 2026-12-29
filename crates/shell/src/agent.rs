//! The agent's own layer, always on top: the pill you talk to, what it just
//! said, and the conversation that the pill grows into. Only this is glass.
use crate::{ease::Ease, hand::{Glow, On}, words::Role, Page};
use alloc::{format, borrow::Cow, string::String, vec::Vec};
use core::ops::Range;
use fos_harness::{Chat, ChatItem, Did, State, THE_SYSTEM};
use fos_ui::{breaks, span, stops, unfocus, wrap, wrap_well, Canvas, Fonts, Rect, Selection, Style, Theme, REACH};

const PILL: i32 = 54;
const PILL_W: i32 = 440;
const OPEN_W: i32 = 640;
pub const BOTTOM: i32 = 20;
/// The same above a phone's keyboard.
pub const OVER_KEYBOARD: i32 = 8;
const RADIUS: i32 = 27;
const CHIP: i32 = 32;
/// Space for the line between the conversation and the prompt.
const RULE: i32 = 12;
/// Space the pill takes at the bottom of the screen.
pub const FOOT: i32 = PILL + 2 * BOTTOM + 20;
/// How far the middle of the pill is above the bottom.
pub const PILL_MIDDLE: i32 = BOTTOM + PILL / 2;
pub const PACE: i64 = 70;
const FADE: i64 = 90;
/// How fast other words take the place of those in the bubble.
const SWAP_MS: i64 = 60;
/// A finger that took the bubble down this far puts it away, and this far down it can't be seen.
const AWAY: i32 = 24;
const SUNK: i32 = 96;
/// A finger that pushed the conversation down this far closes it.
const CLOSES: i32 = 60;
/// Lines that the bubble has room for.
const SAID: usize = 5;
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
    /// How far it's pulled past an end, and how far it can scroll.
    pub pull: Ease,
    pub most: i32,
    /// What it just said, for how many more milliseconds, and how visible that is.
    said: Option<ChatItem>,
    said_ms: u64,
    bubble: Ease,
    /// The size of the bubble, on its way to that of the words in it.
    bubble_w: Ease,
    bubble_h: Ease,
    /// How well its words can be seen, and what kind they are.
    swap: Ease,
    /// How far the names of the pages are scrolled, and where they are.
    strip: Ease,
    strip_at: Rect,
    /// How far the bubble is above the middle of the pill, as far as it has come in.
    over: i32,
    /// How far a finger pulls it down, and whether one still does.
    sunk: Ease,
    held: bool,
    /// How far one pushes the open conversation back into the pill, and whether what is in it still goes along with that.
    low: i32,
    slid: bool,
    /// How an answer began that was put away while it was still coming.
    waved: Option<String>,
    kind: u32,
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
    /// Where a request can be undone or an app's news leads to it, as far as it can be seen.
    links: Vec<(Rect, Touch)>,
    /// All of those in the conversation, from the first to the last.
    all_links: Vec<Touch>,
    /// The app whose news the bubble has.
    news: Option<String>,
    /// Which button had the focus.
    picked: Option<Touch>,
    /// Where a problem can be put away.
    close: Option<Rect>,
    /// Whether the prompt is empty while something is going on, so that the button can stop it.
    /// The request that the round button stops.
    stops: Option<u64>,
    /// The bubble has a warning of the system's.
    warns: bool,
    /// What it says that has to be put away.
    problem: String,
    panel: Rect,
    bubble_at: Rect,
    /// What the bubble stands on: the middle of the pill, or the foot of the page.
    stands_on: i32,
    /// The page dimmed and out of focus, for behind an open conversation.
    far: Vec<u32>,
    glass: Glass,
    /// The conversation, broken into lines this wide.
    told: Vec<Told>,
    /// Where each of it is on the screen, as far as it can be seen.
    placed: Vec<Rect>,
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
    /// Where its words begin, how well they can be seen, and which button has the focus.
    from: (i32, i32),
    shown: u32,
    pick: Option<Rect>,
    lit: Vec<Glow>,
}

/// What it said, and below that what the tour says.
#[derive(Clone, Default, PartialEq)]
struct Words {
    said: Vec<String>,
    color: u32,
    /// The request that it was said in, if that can be undone.
    undo: Option<u64>,
    /// It's a problem, which stays until it's put away.
    problem: bool,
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
    /// Let it read a Google account, or go on without.
    Connect,
    NotNow,
}

impl Offer {
    fn label(&self) -> &str {
        match self {
            Offer::Try(text) => text,
            Offer::EndTour => "Skip the tour",
            Offer::Start => "Start",
            Offer::Link(label, _) => label,
            Offer::About => "About this demo",
            Offer::Connect => "Connect Google",
            Offer::NotNow => "Not now",
        }
    }
    /// The one that leads on stands out.
    fn stands_out(&self) -> bool {
        matches!(self, Offer::Try(_) | Offer::Start | Offer::Connect)
    }
}

struct Told {
    item: ChatItem,
    lines: Vec<String>,
    /// The width of the longest line.
    w: i32,
    /// What the request changed, below the last thing said in it.
    did: Option<Changes>,
    /// It leads to the app whose news it is.
    leads: bool,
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
    pick: Option<Pick>,
    lit: Vec<Glow>,
}

/// What has the focus on the glass above the pill, or in it.
#[derive(PartialEq)]
enum Pick {
    Chip(Rect),
    Link(Touch),
    Round,
}

struct Line {
    y: i32,
    stops: Vec<(usize, i32)>,
    part: Range<usize>,
}

/// What a click on this layer means.
#[derive(Clone, Debug, PartialEq)]
pub enum Touch {
    Elsewhere,
    /// The text of the pill.
    Prompt,
    /// What opens the conversation, and closes it again.
    Switch,
    /// The same button, while there is something to send, or to stop.
    Send,
    Stop(u64),
    /// Put away what the bubble says.
    Close(String),
    /// The conversation itself.
    Talk,
    Page(Page),
    /// Undo what this request changed.
    Undo(u64),
    /// Go to the app that this news is from.
    App(String),
    Offer(Offer),
}

/// Whether this is what was put away, or more of it.
fn goes_on(waved: &Option<String>, text: &str) -> bool {
    waved.as_ref().is_some_and(|w| text.starts_with(w.as_str()))
}

/// Two that say the same are two.
fn about(item: &ChatItem) -> String {
    format!("{} {}", item.at, item.text)
}

impl Touch {
    /// What a light on this button fills, of the place to press it.
    pub fn shape(&self, r: Rect) -> Rect {
        // The round one is smaller than the end of the pill.
        if r.w == PILL && r.h == PILL { r.inset(10) } else { r }
    }

    /// In words, for who can't see it.
    pub fn name(&self, open: bool) -> String {
        match self {
            Touch::Switch if open => "Close the conversation".into(),
            Touch::Switch => "Open the conversation".into(),
            Touch::Send => "Send".into(),
            Touch::Stop(_) => "Stop".into(),
            Touch::Close(_) => "Dismiss".into(),
            Touch::Undo(_) => UNDO.into(),
            Touch::Page(page) => page.name().into(),
            Touch::App(name) if name == THE_SYSTEM => "Go Home".into(),
            Touch::App(name) => format!("Open {name}"),
            Touch::Offer(offer) => offer.label().into(),
            Touch::Elsewhere | Touch::Prompt | Touch::Talk => String::new(),
        }
    }
}

/// What the pill shows.
pub struct Talk<'a> {
    /// How far a phone's keyboard lifts what is at the bottom, now and once it has moved.
    pub covered: (i32, i32),
    pub prompt: &'a str,
    pub marked: Selection,
    pub notice: Option<&'a str>,
    pub active: bool,
    /// Which of `buttons` has the focus.
    pub pick: Option<&'a Touch>,
    /// What the pointer lights up.
    pub lit: [Glow; 2],
    /// Whether the blinking caret is there right now.
    pub caret: bool,
    pub playing: bool,
    /// The conversation still fades away, for someone who wants no motion.
    pub fading: bool,
    pub page: &'a Page,
    /// Where the part of the page begins that always stays in sight. The bubble goes above that.
    pub foot: Option<i32>,
    /// What the tour says, and what can be pressed below that.
    pub hint: Option<(String, Vec<Offer>)>,
    /// That is a question, and work waits for the answer.
    pub asks: bool,
}

impl Agent {
    pub fn new(state: &State) -> Agent {
        Agent {
            open: false,
            opened: Ease::default(),
            w: Ease::rest(PILL_W),
            h: Ease::rest(PILL),
            scroll: Ease::default(),
            pull: Ease::default(),
            most: 0,
            said: None,
            said_ms: 0,
            bubble: Ease::default(),
            bubble_w: Ease::default(),
            bubble_h: Ease::default(),
            swap: Ease::rest(256),
            strip: Ease::default(),
            strip_at: Rect::default(),
            over: 0,
            sunk: Ease::default(),
            held: false,
            low: 0,
            slid: false,
            waved: None,
            kind: 0,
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
            links: Vec::new(),
            all_links: Vec::new(),
            news: None,
            picked: None,
            close: None,
            stops: None,
            warns: false,
            problem: String::new(),
            panel: Rect::default(),
            bubble_at: Rect::default(),
            stands_on: 0,
            far: Vec::new(),
            glass: Glass::default(),
            told: Vec::new(),
            placed: Vec::new(),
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
        self.low = 0;
        if open {
            self.scroll = Ease::default();
            self.hush();
        }
    }

    /// Stop saying what it said. True if there was something.
    pub fn hush(&mut self) -> bool {
        core::mem::take(&mut self.said_ms) > 0
    }

    /// Put away this, and not what came after it.
    pub fn put_away(&mut self, what: &str) {
        if self.said.as_ref().is_some_and(|item| about(item) == what) {
            self.hush();
        }
    }

    /// What the bubble says, if it's there: the same words give the same.
    pub fn told(&self) -> Option<(&str, bool)> {
        (self.bubble.target() > 0 && !self.open).then_some((&self.problem, !self.words.hint.is_empty()))
    }

    /// Whether a finger that goes down from here closes the open conversation. On its words that
    /// scrolls to the earlier ones, as long as there are any.
    pub fn closes(&self, x: i32, y: i32) -> bool {
        let p = self.panel;
        let words = Rect { y: p.y + self.above.head, h: p.h - self.above.head - RULE - self.above.foot, ..p };
        self.open && (!words.contains(x, y) || self.ends().0)
    }

    /// A finger takes the bubble along, or the open conversation, but never up from where that stands.
    pub fn sink(&mut self, by: i32) {
        self.held = true;
        if self.open {
            self.slid = true;
            self.low = self.low.saturating_add(by).clamp(0, 9999);
            return;
        }
        let now = self.sunk.target();
        self.sunk = Ease::rest(now.saturating_add(by).clamp(0, 9999));
    }

    /// The finger let go of it. True if that was far enough down to put it away. If not, it comes back.
    pub fn let_go(&mut self) -> bool {
        let far = if self.open { self.low >= CLOSES } else { self.sunk.target() >= AWAY };
        self.low = 0;
        core::mem::take(&mut self.held) && far
    }

    /// Put away what the agent says, also the rest of it if it's still coming.
    pub fn wave_off(&mut self) {
        self.asked = None;
        if let Some(saying) = self.above_pill() {
            self.waved = Some(saying.text.clone());
            self.read();
        } else {
            self.hush();
        }
    }

    /// What it's saying now, unless that was put away. The conversation has it either way.
    fn above_pill(&self) -> Option<&ChatItem> {
        self.saying.as_ref().filter(|s| !goes_on(&self.waved, &s.text))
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
            self.saying = saying.map(|text| ChatItem { from: Chat::Agent, text: text.into(), at: 0, turn: None, app: None, earlier: 0 });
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
            self.hush();
            return;
        };
        self.asked = None;
        // Something else can come in between, such as a timer.
        if item.from == Chat::Agent && goes_on(&self.waved, &item.text) {
            self.waved = None;
            return;
        }
        self.said_ms = match item.from {
            // A problem stays until you've done something about it.
            Chat::Error => u64::MAX,
            // Time to read it, and to think again about what it changed.
            _ => 4000 + 60 * item.text.len() as u64 + if undoable(state, item).is_some() { 4000 } else { 0 },
        };
        self.said = Some(item.clone());
    }

    /// Move on by `ms` milliseconds, or be there at once if it should be `calm`. True if this
    /// layer looks different now.
    pub fn step(&mut self, ms: u64, playing: bool, calm: bool) -> bool {
        let go = |e: &mut Ease, pace: i64| if calm { e.arrive() } else { e.spring(ms, pace) };
        let mut moved = go(&mut self.pull, crate::PULL_MS) | go(&mut self.sunk, crate::PULL_MS) | go(&mut self.w, PACE / 2) | go(&mut self.bubble_w, PACE / 2) | go(&mut self.bubble_h, PACE / 2);
        for scroll in [&mut self.scroll, &mut self.strip] {
            moved |= go(scroll, crate::GLIDE_MS);
        }
        // A finger that has hold of the conversation decides how high it is.
        if !(self.held && self.open) {
            moved |= go(&mut self.h, PACE) | go(&mut self.opened, PACE);
        }
        moved |= self.bubble.spring(ms, FADE) | self.swap.step(ms, SWAP_MS);
        moved |= self.orbit.spring(ms, ORBIT_MS) | self.sends.spring(ms, PACE);
        // The light keeps going round until the ring has closed.
        if self.working || self.orbit.get() > 0 {
            self.angle = (self.angle + (ms * 65536 / if calm { 4 * TURN_MS } else { TURN_MS }) as i32) & 0xffff;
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

    /// All that can be pressed here now, from top to bottom.
    pub fn buttons(&self) -> Vec<(Rect, Touch)> {
        let mut all = Vec::new();
        if self.open {
            all.extend(self.above.chips.iter().map(|(r, page, _)| (r.intersect(&self.strip_at), Touch::Page(page.clone()))));
        }
        // In the conversation, some can be out of sight.
        let place = |touch: &Touch| self.links.iter().find(|l| l.1 == *touch).map_or(Rect::default(), |l| l.0);
        let links = if self.open { &self.all_links[..] } else { &[] };
        all.extend(links.iter().map(|touch| (place(touch), touch.clone())));
        if self.bubble.target() > 0 && !self.open {
            all.extend(self.links.iter().cloned());
            all.extend(self.close.map(|r| (r, Touch::Close(self.problem.clone()))));
            all.extend(self.offers.iter().map(|(r, offer)| (*r, Touch::Offer(offer.clone()))));
        }
        let p = self.panel;
        if has_button(p) {
            let does = if self.sends.target() > 0 { Touch::Send } else { self.stops.map_or(Touch::Switch, Touch::Stop) };
            all.push((Rect::new(p.x + p.w - PILL, p.y + p.h - PILL, PILL, PILL), does));
        }
        all
    }

    /// The button here. Beside one still counts, unless it's on another.
    pub fn button_at(&self, x: i32, y: i32) -> Option<(Rect, Touch)> {
        let buttons = self.buttons();
        let at = |large: bool| buttons.iter().find(|(r, _)| !r.is_empty() && if large { crate::large(*r) } else { *r }.contains(x, y));
        at(false).or_else(|| at(true).filter(|_| self.bubble_has(x, y) || self.open && self.panel.contains(x, y))).cloned()
    }

    /// This one, if it's still here. Another one can be in its place.
    pub fn button(&self, touch: &Touch) -> Option<(Rect, Touch)> {
        self.buttons().into_iter().find(|(_, t)| t == touch)
    }

    /// Whether this one of the buttons is in the bubble.
    pub fn in_bubble(&self, touch: &Touch) -> bool {
        self.button(touch).is_some_and(|(r, _)| self.bubble_has(r.x + r.w / 2, r.y + r.h / 2))
    }

    /// Someone is on what it says, so it stays for now, and a moment longer.
    pub fn linger(&mut self, ms: u64) {
        if self.said_ms > 0 {
            self.said_ms = self.said_ms.max(crate::LINGER_MS).saturating_add(ms);
        }
    }

    /// The bubble, and what a press on it does, if this is in it.
    pub fn bubble(&self, x: i32, y: i32) -> Option<(Rect, Touch)> {
        self.bubble_has(x, y).then(|| (self.bubble_at, self.click(x, y)))
    }

    fn bubble_has(&self, x: i32, y: i32) -> bool {
        self.bubble.target() > 0 && self.bubble_at.contains(x, y)
    }

    pub fn click(&self, x: i32, y: i32) -> Touch {
        if let Some((_, touch)) = self.button_at(x, y) {
            return touch;
        }
        let bubble = self.bubble_has(x, y);
        if bubble {
            // What only the bubble says isn't in the conversation.
            return match &self.news {
                _ if self.warns => Touch::Close(self.problem.clone()),
                Some(app) => Touch::App(app.clone()),
                None => Touch::Switch,
            };
        }
        match () {
            _ if !self.panel.contains(x, y) => Touch::Elsewhere,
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

    /// Where the caret is in the prompt, with the room after it.
    pub fn caret_at(&self, caret: usize) -> Rect {
        let Some(l) = self.lines.iter().rev().find(|l| l.part.start <= caret).or(self.lines.first()) else { return Rect::default() };
        let x = l.stops.iter().find(|s| s.0 >= caret).or(l.stops.last()).map_or(self.panel.x + PILL, |s| s.1);
        Rect::new(x, l.y, (self.panel.x + self.panel.w - PILL - x).max(0), Style::BODY.line_height())
    }

    /// Whether the conversation is at its top, and at its end.
    pub fn ends(&self) -> (bool, bool) {
        (self.scroll.target() >= self.most, self.scroll.target() <= 0)
    }

    /// The parts of `r` that neither the pill nor the bubble is in front of.
    pub fn uncovered(&self, r: Rect) -> Vec<Rect> {
        let bubble = if self.bubble.target() > 0 { self.bubble_at } else { Rect::default() };
        around(r, self.panel).into_iter().flat_map(|part| around(part, bubble)).collect()
    }

    /// Whether one of these is behind this layer, or its shadow.
    pub fn is_near(&self, all: &[Rect]) -> bool {
        // Once it opens, all of the page is behind it.
        self.open || self.opened.get() > 0 || self.glass.opened > 0 || all.iter().any(|r| !r.intersect(&self.glass.covers).is_empty())
    }

    /// Whether nothing of this layer can come here on a screen of this size, not even its shadow.
    pub fn leaves(&self, r: &Rect, full: Rect) -> bool {
        let pill = Rect::new((full.w - PILL_W) / 2, 0, PILL_W, full.h);
        !self.open && self.opened.get() == 0 && self.w.get() <= PILL_W && reach(pill).intersect(r).is_empty()
    }

    /// Whether it's what the pointer is on, and not the page.
    pub fn covers(&self, x: i32, y: i32) -> bool {
        self.panel.contains(x, y) || self.bubble.target() > 0 && self.bubble_at.contains(x, y)
    }

    /// Scroll the names of the pages, if this is on them.
    pub fn pan_pages(&mut self, x: i32, y: i32, dx: i32) -> bool {
        let on = self.open && crate::large(self.strip_at).contains(x, y);
        if on {
            self.strip.push(dx.clamp(-self.strip.target(), i32::MAX));
        }
        on
    }

    /// Whether what the bubble says stays until someone does something about it.
    pub fn stays(&self) -> bool {
        self.bubble.target() > 0 && !self.open && (self.said_ms == u64::MAX || !self.words.hint.is_empty())
    }

    /// How far above what it stands on the bubble ends once it's there.
    pub fn stood(&self) -> i32 {
        (self.stands_on - self.bubble_at.y).max(0)
    }

    /// What it says, in the bubble or in the conversation.
    pub fn words(&self) -> Vec<(Role, String, Rect)> {
        let mut out = Vec::new();
        if self.open {
            let last = self.told.iter().rposition(|t| t.item.from != Chat::User);
            for (i, told) in self.told.iter().enumerate() {
                let who = match told.item.from {
                    Chat::User => "You: ",
                    Chat::Error => "Problem: ",
                    // An app's news begins with its name.
                    Chat::System if told.item.app.is_none() => "System: ",
                    _ => "",
                };
                let role = match last {
                    Some(n) if n == i && self.saying.is_some() => Role::Saying,
                    Some(n) if n == i => Role::Said,
                    _ => Role::Text,
                };
                out.push((role, alloc::format!("{who}{}", told.item.text), self.placed.get(i).copied().unwrap_or_default()));
            }
            if self.told.is_empty() {
                out.push((Role::Text, NOTHING_YET.into(), self.strip_at));
            }
        } else if self.bubble.target() > 0 {
            let words = self.words.said.iter().chain(&self.words.hint).cloned().collect::<Vec<_>>().join(" ");
            out.push((if self.above_pill().is_some() { Role::Saying } else { Role::Said }, words, self.bubble_at));
        }
        out
    }

    /// How much earlier the page has to be gone at its end, because something was said there.
    pub fn stands(&self) -> i32 {
        self.over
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
        self.working = !state.turns.is_empty() && !waiting && !talk.asks;
        self.orbit.aim(if self.working { 256 } else { 0 });
        let nothing = talk.prompt.trim().is_empty();
        self.sends.aim(if nothing { 0 } else { 256 });
        self.stops = state.turns.keys().next_back().copied().filter(|_| nothing);
        self.warns = talk.notice.is_some();

        // How large everything should be.
        let open_w = OPEN_W.min(full.w - 32);
        // The hint, unless there is something more important to say.
        let hint = talk.hint.as_ref().filter(|_| !self.open && (talk.asks || state.turns.is_empty()) && talk.notice.is_none());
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
        let mut chips = if talking { self.chips_for(state, talk.page, fonts) } else { Vec::new() };
        let head = chips.last().map_or(0, |(r, _, _)| r.y + CHIP + 24);
        // Bring what gets the focus into sight, and let nothing go past its end.
        let fresh_pick = talk.pick.filter(|_| talk.pick != self.picked.as_ref());
        let row = chips.last().map_or(0, |(r, _, _)| r.x + r.w);
        let hidden = (row - (open_w - 40)).max(0);
        if let Some((r, _, _)) = fresh_pick.and_then(|t| chips.iter().find(|(_, page, _)| *t == Touch::Page(page.clone()))) {
            let (low, high) = (r.x + r.w + 24 - (open_w - 40), r.x - 24);
            self.strip.aim(self.strip.target().max(low).min(high));
        }
        self.strip.clamp(0, hidden);
        let (mut chat_h, mut more) = (0, false);
        if talking {
            let most = (bottom_then - 2 * BOTTOM - 24 - head - foot - RULE).max(60);
            let news = self.listen_again(state, open_w - 40, fonts);
            if news {
                self.above = Above::default();
            }
            let mut links = Vec::new();
            let total = self.chat(None, (0, 0), fonts, t, &mut links, &mut Vec::new());
            chat_h = total.min(most);
            self.all_links = links.iter().rev().map(|l| l.1.clone()).collect();
            // Bring what gets the focus into sight.
            if let Some((r, _)) = fresh_pick.and_then(|t| links.iter().find(|l| *t == l.1)) {
                let (low, high) = (-(r.y + r.h) - 8, -r.y + 24 - chat_h);
                self.scroll.aim(self.scroll.target().min(low).max(high).max(0));
            }
            self.most = total - chat_h;
            self.scroll.clamp(0, self.most);
            more = self.scroll.get() < self.most;
        }
        self.w.aim(if small { PILL } else { w });
        let all = head + chat_h + RULE + foot;
        self.h.aim(if self.open { all } else { foot });
        if self.held && self.open {
            let low = self.low.min(all - foot);
            (self.h, self.opened) = (Ease::rest(all - low), Ease::rest(256 - 256 * low / (all - foot)));
            self.h.aim(all);
            self.opened.aim(256);
        }
        self.slid &= self.held || self.h.get() != self.h.target();
        // What is in it slides down behind the prompt.
        let slid = if self.slid { (all - self.h.get()).max(0) } else { 0 };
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
        // It's never wider than that.
        let pill_w = PILL_W.min(full.w - 32);
        let most = pill_w - 36;
        if state.turns.is_empty() {
            (self.asked, self.waved) = (None, None);
        }
        let saying = self.saying.as_ref().filter(|s| !goes_on(&self.waved, &s.text));
        let answers = saying.is_some();
        let said = saying.or(self.said.as_ref().filter(|_| self.said_ms > 0)).or(self.asked.as_ref());
        let (text, color) = match (talk.notice, said) {
            (Some(n), _) => (Some(n.into()), t.warn),
            (_, Some(item)) => {
                let color = match item.from {
                    Chat::Error => t.bad,
                    Chat::User => t.muted,
                    _ => t.text,
                };
                (Some(sentence(item)), color)
            }
            _ => (None, t.text),
        };
        self.problem = talk.notice.map(String::from).or(said.map(about)).unwrap_or_default();
        let turn = said.filter(|_| talk.notice.is_none()).and_then(|item| undoable(state, item));
        let news = said.filter(|_| talk.notice.is_none()).filter(|item| leads(state, item)).and_then(|item| item.app.clone());
        let shown = !self.open && (text.is_some() || hint.is_some());
        // It waits until the words of the conversation are gone.
        let shown = shown && self.opened.get() < 96 && !talk.fading;
        self.bubble.aim(if shown { 256 } else { 0 });
        // What was put away fades where the finger left it. Anything else goes back to its place.
        if self.bubble.get() == 0 {
            self.sunk = Ease::default();
        } else if shown && !self.held {
            self.sunk.aim(0);
        }
        // Undo sits beside what was said.
        let undo_w = undo_width(fonts);
        // More of an answer that was already coming.
        let mut streams = false;
        // While it fades, it keeps what it had.
        if shown {
            self.news = news;
            let side = turn.map_or(0, |_| undo_w + 6) + if self.said_is_problem(talk, said) { CLOSE + 4 } else { 0 };
            let mut lines = text.map_or(Vec::new(), |n| if answers { wrap(fonts, body, &n, most - side) } else { wrap_well(fonts, body, &n, most - side, true) });
            if lines.len() > SAID {
                if answers {
                    // The newest words are the ones to read.
                    lines.drain(..lines.len() - SAID);
                    lines[0].insert(0, '…');
                } else {
                    lines.truncate(SAID);
                    let last = &mut lines[SAID - 1];
                    while fonts.width(body, last) > most - side - 14 && last.pop().is_some() {}
                    last.push('…');
                }
            }
            self.words = Words { said: lines, color, undo: turn, problem: self.said_is_problem(talk, said), hint: hint.map_or(Vec::new(), |(h, _)| wrap_well(fonts, body, h, most, true)) };
            self.offers = hint.iter().flat_map(|(_, offers)| offers).map(|o| (Rect::default(), o.clone())).collect();
            // Other words come in softly, but not each of an answer that is still coming.
            let kind = 1 + if answers { 1 } else { color << 2 | hint.is_some() as u32 };
            let before = core::mem::replace(&mut self.kind, kind);
            streams = before == kind && answers;
            if before != kind {
                self.swap = Ease::rest(0);
                self.swap.aim(256);
            }
        }
        let words = self.words.clone();
        // Side by side, or below each other where that doesn't fit.
        let (mut wide, mut x, mut y) = (0, 0, words.height() + if words.hint.is_empty() { 0 } else { 10 });
        for (r, offer) in &mut self.offers {
            let w = (fonts.width(body, offer.label()) + 26).min(most);
            if x > 0 && x + w > most {
                (x, y) = (0, y + CHIP + 8);
            }
            *r = Rect::new(x, y, w, CHIP);
            x += w + 6;
            wide = wide.max(x - 6);
        }
        let mut widest = |lines: &[String]| lines.iter().map(|l| fonts.width(body, l)).max().unwrap_or(0);
        let (said_w, hint_w) = (widest(&words.said), widest(&words.hint));
        let side = words.undo.map_or(0, |_| undo_w + 6) + if words.problem { CLOSE + 4 } else { 0 };
        let mut bubble_w = (said_w + side).max(hint_w).max(wide) + 36;
        // Almost as wide as the pill would look like a mistake.
        if bubble_w > pill_w - 48 {
            bubble_w = pill_w;
        }
        if streams {
            // Words that wrap shouldn't make it twitch.
            bubble_w = bubble_w.max(self.bubble_w.target().min(most + 36));
        }
        // Words alone at its foot have air of their own.
        let foot_air = |y: i32| if self.offers.iter().any(|(r, o)| r.y == y && o.stands_out()) { 4 } else { -4 };
        let bubble_h = self.offers.last().map_or(words.height(), |(r, _)| r.y + CHIP + foot_air(r.y)) + 20;
        let rise = 12 - (256 - self.bubble.get()) * 10 / 256;
        // It's as large as its words will be, and what is drawn is on its way there.
        let pill = bottom - BOTTOM - foot;
        // On a low screen, not all of it may fit above the foot of the page.
        let under = talk.foot.map_or(pill, |y| y.max(crate::TOP + bubble_h + 12).min(pill));
        self.stands_on = talk.foot.unwrap_or(bottom - PILL_MIDDLE);
        self.bubble_at = Rect::new((full.w - bubble_w) / 2, under - rise - bubble_h, bubble_w, bubble_h);
        if self.bubble.get() == 0 || !shown {
            (self.bubble_w, self.bubble_h, self.swap) = (Ease::rest(bubble_w), Ease::rest(bubble_h), Ease::rest(256));
        }
        self.bubble_w.aim(bubble_w);
        self.bubble_h.aim(bubble_h);
        self.bubble_w.clamp(0, full.w - 32);
        // First the page makes room, then the bubble comes, and it leaves the other way round. Together,
        // two texts would be read through each other.
        let sunk = self.sunk.get();
        let visible = ((2 * self.bubble.get() - 256).clamp(0, 256) * (SUNK - sunk).max(0) / SUNK) as u32;
        for (r, _) in &mut self.offers {
            (r.x, r.y) = (r.x + self.bubble_at.x + 18, r.y + self.bubble_at.y + 10);
        }
        let b = self.bubble_at;
        let said_h = words.said.len() as i32 * body.line_height();
        let undo = words.undo.map(|_| Rect::new(b.x + b.w - undo_w - 9, b.y + 10 + (said_h - UNDO_H) / 2, undo_w, UNDO_H));
        let words_end = b.x + 18 + said_w;
        self.close = words.problem.then(|| Rect::new(b.x + b.w - CLOSE - 8, b.y + 6, CLOSE, CLOSE)).filter(|_| shown);
        self.links = undo.zip(words.undo.map(Touch::Undo)).filter(|_| shown).into_iter().collect();
        // What fades keeps its lines, and those may be from when the screen was wider.
        let fits = shown || b.w <= full.w;
        // Everything keeps its distance to the bottom while the panel grows.
        let (left, top) = ((full.w - open_w) / 2, bottom - BOTTOM - foot - RULE - chat_h - head + slid);
        let above_rule = Rect { h: (bottom - BOTTOM - foot - RULE).max(0), ..full };
        for (r, _, _) in &mut chips {
            (r.x, r.y) = (r.x + left + 20 - self.strip.get(), r.y + top + 16);
        }
        self.strip_at = Rect::new(left + 20, top + 16, open_w - 40, CHIP).intersect(&full);
        self.picked = talk.pick.cloned();
        let chips_same = self.above.chips == chips;
        self.above.chips.clone_from(&chips);
        self.panel = panel;
        let picked = talk.pick.and_then(|t| self.button(t));
        let (now_w, now_h) = (self.bubble_w.get(), self.bubble_h.get());
        let at = Rect::new((full.w - now_w) / 2, b.y + b.h - now_h, now_w, now_h);
        self.over = (self.stands_on - at.y).max(0) * (2 * self.bubble.get()).clamp(0, 256) / 256;
        let round = Rect::new(panel.x + panel.w - PILL, panel.y + panel.h - PILL, PILL, PILL).inset(10);
        let lit = |in_bubble: bool| -> Vec<Glow> {
            let ours = talk.lit.iter().filter(|l| matches!(l.on, On::Agent | On::Round) && l.much > 0);
            let ours = ours.filter(|l| in_bubble == (!self.open && l.on == On::Agent && b.contains(l.rect.x, l.rect.y)));
            // Its light goes along with the button.
            ours.map(|l| if l.on == On::Round { Glow { rect: round, ..*l } } else { *l }).collect()
        };
        // It's drawn where the finger has it, while its place stays where it was.
        let lower = |r: Rect| Rect { y: r.y + sunk, ..r };
        let bubble = (visible > 0 && words != Words::default() && fits).then(|| Bubble {
            at: lower(at), visible, words, offers: self.offers.iter().map(|(r, o)| (lower(*r), o.clone())).collect(),
            undo: undo.map(lower), from: (b.x, b.y + sunk), shown: self.swap.get() as u32,
            pick: picked.as_ref().map(|p| p.0).filter(|r| !self.open && b.contains(r.x, r.y)).map(lower),
            lit: lit(true).into_iter().map(|l| Glow { rect: lower(l.rect), ..l }).collect(),
        });

        // Clipping hides what sticks out, so the tests look for it here, at any size.
        let inside = |r: &Rect, of: &Rect| r.x >= of.x && r.x + r.w <= of.x + of.w;
        debug_assert!(inside(&panel, &full), "the pill sticks out: {panel:?}");
        if let Some(b) = &bubble {
            // It's drawn no wider than the screen, but it shouldn't need to be more.
            debug_assert!(inside(&b.at, &full) && (!shown || inside(&self.bubble_at, &full)), "the bubble sticks out: {:?}", self.bubble_at);
            debug_assert!(!shown || words_end <= b.undo.map_or(i32::MAX, |u| u.x), "the words go under Undo");
            debug_assert!(b.offers.iter().map(|(r, _)| r).chain(&b.undo).all(|r| inside(r, &self.bubble_at)), "a button sticks out of the bubble");
        }
        debug_assert!(inside(&self.strip_at, &full.inset(16)), "the names of the pages stick out: {:?}", self.strip_at);

        let bubble_pick = bubble.as_ref().and_then(|b| b.pick);
        // Which part of the page behind this layer looks different.
        let opened = self.opened.get();
        let mut dirty = fresh;
        if !talking {
            self.far.clear();
        } else if self.far.len() != page.len() {
            self.far.resize(page.len(), 0);
            unfocus(page, (full, c.scale()), full, &mut self.far, t);
        } else if !fresh.is_empty() {
            dirty = unfocus(page, (full, c.scale()), fresh, &mut self.far, t);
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
                c.glass(panel, RADIUS, 256, t);
            });
            let px = if same { c.read(covers) } else { Vec::new() };
            self.glass = Glass { covers, panel, opened, bubble, px };
        }

        // On kept glass, only what is new has to be drawn.
        let pick = picked.filter(|_| bubble_pick.is_none()).map(|(r, touch)| match touch {
            Touch::Undo(_) | Touch::App(_) => Pick::Link(touch),
            _ if r.w == PILL => Pick::Round,
            _ => Pick::Chip(r),
        });
        let above = Above { scroll: self.scroll.get() - self.pull.get(), foot, head, chat_h, chips: if talking { chips } else { Vec::new() }, pick, lit: lit(false) };
        let pill = Rect { y: panel.y + panel.h - foot, h: foot, ..panel };
        // While the panel still grows, its lowest part can be taller than all of it.
        let on = if keep && chips_same && above == self.above { pill } else { panel }.intersect(&panel).intersect(&full);
        self.above = above;
        let mut links = Vec::new();
        c.clipped(on, |c| {
            if keep {
                c.put(on, covers, &self.glass.px);
            }
            // The words are there only while the glass is wide enough for them, with their 20 at each side.
            let mut room = (panel.w - (open_w - 40)) * 256 / 40;
            if opened < 256 && slid == 0 {
                // And high enough, with 16 above the names.
                room = room.min((panel.h - (head + chat_h + RULE + foot - 16)) * 256 / 16);
            }
            let seen = ((opened - 96) * 256 / 160).min(room).clamp(0, 256) as u32;
            let words = if seen < 256 && talking { Rect { h: (panel.h - foot).max(0), ..panel }.intersect(&on) } else { Rect::default() };
            let empty = c.read(words);
            c.clipped(panel.inset(1), |c| {
                // Names that go on past a side fade out there.
                let strip = self.strip_at;
                let ends = [(strip.x, 1, self.strip.get() > 0), (strip.x + strip.w, -1, self.strip.get() < hidden)];
                let ends = ends.map(|(x, way, more)| (x, way, if more { Rect::new(x.min(x + way * NAMES_FADE), strip.y, NAMES_FADE, strip.h).intersect(&panel).intersect(&full) } else { Rect::default() }));
                let under = ends.map(|(_, _, r)| c.read(r));
                c.clipped(strip.intersect(&above_rule), |c| {
                    for (r, page, name) in &self.above.chips {
                        let on = page == talk.page;
                        if on {
                            c.rounded(*r, CHIP / 2, t.control);
                        }
                        c.text(fonts, if on { Style::STRONG } else { body }, r.x + CHIP_PAD, r.y + 5, if on { t.text } else { t.muted }, name);
                    }
                    for ((x, way, r), under) in ends.iter().zip(&under) {
                        c.melt_aside(*r, under, (x + way * NAMES_FADE, *x));
                    }
                });
                if talking {
                    let seen = Rect::new(left, top + head, open_w, chat_h).intersect(&above_rule);
                    let mut placed = Vec::new();
                    // What scrolls out at the top fades into the glass.
                    let edge = Rect { h: 18.min(seen.h), ..seen }.intersect(&panel).intersect(&full);
                    let glass = if more { c.read(edge) } else { Vec::new() };
                    c.clipped(seen, |c| {
                        self.chat(Some(c), (left + 20, top + head + chat_h + self.above.scroll), fonts, t, &mut links, &mut placed);
                        if let Some((r, _)) = links.iter().find(|l| matches!(&self.above.pick, Some(Pick::Link(touch)) if *touch == l.1)) {
                            draw_ring(*r, c, t);
                        }
                    });
                    if more {
                        c.melt(edge, &glass, (seen.y + 18, seen.y));
                    }
                    let line = Rect::new(left + 20, top + head + chat_h - slid + RULE / 2, open_w - 40, 1);
                    c.fill(line, t.edge);
                    self.placed = placed.iter().rev().map(|r| r.intersect(&seen)).collect();
                    // Only what can be seen can be pressed.
                    links.iter_mut().for_each(|(r, _)| *r = r.intersect(&seen));
                }
            });
            if !words.is_empty() {
                let all = c.read(words);
                c.fade(words, words, &empty, &all, seen);
            }
            self.draw_foot(panel, foot, talk, waiting, c, fonts, t);
            self.above.lit.iter().for_each(|l| draw_light(l, c, t));
            match self.above.pick {
                Some(Pick::Chip(r)) => draw_ring(r, c, t),
                Some(Pick::Round) => draw_ring(round, c, t),
                _ => {}
            }
        });
        if self.open {
            self.links = links;
        }
        dirty.around(&on)
    }

    /// The page, further out of focus and dimmer the more the conversation is open.
    fn behind(&self, page: &[u32], r: Rect, c: &mut Canvas) {
        match self.opened.get() as u32 {
            0 => c.put(r, c.size, page),
            opened => c.fade(r, c.size, page, &self.far, opened),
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
            o.item == **item && o.leads == leads(state, item) && old == did.map(|d| (d, undoable(state, item), undone(item)))
        };
        if self.told_w == w && self.told.len() == items.len() && self.told.iter().zip(&items).all(|(o, i)| same(o, i)) {
            return false;
        }
        let body = Style::BODY;
        let tell = |(item, did): &(&ChatItem, Option<&Did>)| {
            let (text, w) = (sentence(item), if item.from == Chat::User { w * 3 / 4 - 28 } else { w });
            // Words that are still coming stay where they are.
            let coming = item.at == 0 && item.turn.is_none();
            // An app's news is a side matter here.
            let style = if item.app.is_some() { Style::CAPTION } else { body };
            let lines = if coming { wrap(fonts, body, &text, w) } else { wrap_well(fonts, style, &text, w, item.from == Chat::User) };
            let widest = lines.iter().map(|l| fonts.width(style, l)).max().unwrap_or(0);
            let did = did.map(|d| changes(d, undoable(state, item), undone(item), w, fonts));
            Told { item: (*item).clone(), lines, w: widest, did, leads: leads(state, item) }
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
    /// measures. Returns the height, and in `links` what can be pressed.
    fn chat(&self, mut c: Option<&mut Canvas>, (x, end): (i32, i32), fonts: &mut Fonts, t: &Theme, links: &mut Vec<(Rect, Touch)>, placed: &mut Vec<Rect>) -> i32 {
        let body = Style::BODY;
        let line_h = body.line_height();
        let mut y = end - 4;
        for Told { item, lines, w, did, leads } in self.told.iter().rev() {
            if let Some(did) = did {
                let small = Style::CAPTION;
                y -= (did.lines.len() as i32 * small.line_height() + 10).max(UNDO_H);
                if let Some(c) = &mut c {
                    c.rounded(Rect::new(x, y + 12, 7, 7), 4, t.muted);
                    for (i, l) in did.lines.iter().enumerate() {
                        c.text(fonts, small, x + 16, y + 6 + i as i32 * small.line_height(), t.muted, l);
                    }
                }
                if let Some(turn) = did.undo {
                    let r = Rect::new(x + 16 + did.w + 10, y, undo_width(fonts), UNDO_H);
                    if let Some(c) = &mut c {
                        draw_undo(r, c, fonts, t);
                    }
                    links.push((r, Touch::Undo(turn)));
                }
                y -= 8;
            }
            if let Some(app) = &item.app {
                let small = Style::CAPTION;
                let h = lines.len() as i32 * small.line_height();
                // Small words right above the line need more air.
                y -= h + if placed.is_empty() { 4 } else { 0 };
                let r = Rect::new(x, y, *w, h);
                placed.push(r);
                if *leads {
                    links.push((r.inset(-6), Touch::App(app.clone())));
                }
                if let Some(c) = &mut c {
                    for (i, l) in lines.iter().enumerate() {
                        c.text(fonts, small, x, y + i as i32 * small.line_height(), t.muted, l);
                    }
                }
                y -= 14;
                continue;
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
            placed.push(Rect::new(left, y, *w, h));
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
            let lines = wrap_well(fonts, body, NOTHING_YET, self.told_w.max(100), false);
            y -= lines.len() as i32 * line_h + 14;
            if let Some(c) = &mut c {
                for (i, l) in lines.iter().enumerate() {
                    c.text(fonts, body, x, y + 7 + i as i32 * line_h, t.muted, l);
                }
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
                    _ if talk.playing => "Press Ctrl+K to ask for something",
                    _ if waiting => "Waiting for the network",
                    _ if self.working => "Working…",
                    _ if talk.asks => "Waiting for you",
                    _ => "Ask for anything",
                };
                c.text(fonts, body, x, y, t.muted, hint);
            }
            // Where a line wraps, the caret goes to the start of the next.
            let caret = self.lines.iter().rev().find_map(|l| Some((l.y, l.stops.iter().find(|s| s.0 == talk.marked.caret)?.1)));
            if let Some((y, x)) = caret.filter(|_| talk.active && talk.caret) {
                c.fill(Rect::new(x - 3, y + 1, 2, 19), t.text);
            }
        });
        if has_button(p) {
            let (x, y) = (p.x + p.w - PILL / 2, middle);
            c.rounded(Rect::new(x - 17, y - 17, 34, 34), 17, t.control);
            let sends = self.sends.get();
            let r = 17 * sends / 256;
            c.rounded(Rect::new(x - r, y - r, 2 * r, 2 * r), r, t.text);
            let (sign, color) = match () {
                _ if sends >= 128 => ("arrow-up", t.bg),
                _ if self.stops.is_some() => return c.rounded(Rect::new(x - 6, y - 6, 12, 12), 3, t.text),
                _ if self.open => ("chevron-down", t.text),
                _ => ("message-circle", t.text),
            };
            c.icon(fonts, sign, Rect::new(x - 9, y - 9, 18, 18), color);
        }
    }

    /// The pages to go to, in one row that starts at 0, 0: Home, this one, and then the
    /// screens that changed last. The rest is on Home.
    fn chips_for(&self, state: &State, page: &Page, fonts: &mut Fonts) -> Vec<(Rect, Page, String)> {
        let mut pages = Vec::from([Page::Home]);
        let mut views: Vec<_> = state.views.iter().collect();
        views.sort_by_key(|(_, v)| core::cmp::Reverse(v.touched));
        let views = views.into_iter().take(NAMED).map(|(name, _)| Page::View(name.clone()));
        for p in core::iter::once(page.clone()).chain(views).chain([Page::Files, Page::History, Page::Help]) {
            if !pages.contains(&p) {
                pages.push(p);
            }
        }
        let (mut x, mut chips) = (0, Vec::new());
        for p in pages {
            let name: String = p.name().chars().take(24).collect();
            let wide = fonts.width(Style::STRONG, &name) + 2 * CHIP_PAD;
            chips.push((Rect::new(x, 0, wide, CHIP), p, name));
            x += wide + 2;
        }
        chips
    }

    /// Whether the bubble says what went wrong.
    fn said_is_problem(&self, talk: &Talk, said: Option<&ChatItem>) -> bool {
        talk.notice.is_none() && said.is_some_and(|i| i.from == Chat::Error)
    }
}

/// Between the edge of a chip and its name.
const CHIP_PAD: i32 = 13;
/// How many screens have their name above the conversation. Home has all of them.
const NAMED: usize = 12;
/// Where names go on past the side, this much of them fades.
const NAMES_FADE: i32 = 28;
/// How large what puts a problem away is.
const CLOSE: i32 = 28;
const UNDO: &str = "Undo";
const UNDO_H: i32 = 28;

fn undo_width(fonts: &mut Fonts) -> i32 {
    fonts.width(Style::STRONG, UNDO) + 20
}

fn draw_undo(r: Rect, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
    c.text(fonts, Style::STRONG, r.x + 10, r.y + 3, t.text, UNDO);
}

fn draw_light(l: &Glow, c: &mut Canvas, t: &Theme) {
    c.rounded(l.rect, l.radius, t.text | (255 - l.much as u32) << 24);
}

/// The ring around what has the focus.
fn draw_ring(r: Rect, c: &mut Canvas, t: &Theme) {
    c.ring(r, r.h / 2, 2, t.accent);
}

/// The request that this was said in, if it can be undone.
fn undoable(state: &State, item: &ChatItem) -> Option<u64> {
    item.turn.filter(|t| state.undoable(*t))
}

/// Whether this is the news of an app that is still there, or of an update that Home has more about.
fn leads(state: &State, item: &ChatItem) -> bool {
    item.app.as_ref().is_some_and(|app| state.views.contains_key(app) || app == THE_SYSTEM && (state.updating || state.versions.as_ref().is_some_and(|v| v.ready.is_some())))
}

const NOTHING_YET: &str = "Nothing yet. Ask for a screen, a game, or anything else.";

/// What was said. A problem often comes as the end of a sentence of ours, and here it's all of it.
fn sentence(item: &ChatItem) -> Cow<'_, str> {
    let first = item.text.split(' ').next().unwrap_or_default();
    if item.from != Chat::Error || !first.chars().all(|c| c.is_ascii_lowercase() || c == '\'') {
        return item.text.as_str().into();
    }
    let mut text = item.text.clone();
    text[..1].make_ascii_uppercase();
    if !text.ends_with(['.', '!', '?']) {
        text.push('.');
    }
    text.into()
}

/// The first of what it did, and how much more there was. History has all of it.
fn in_short(did: &Did) -> String {
    const NAMED: usize = 3;
    let mut words = did.what.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
    if did.what.len() > NAMED {
        words += &alloc::format!(", and {} more", did.what.len() - NAMED);
    }
    words
}

/// What a request changed, as a sentence in lines, with space for the button.
fn changes(did: &Did, undo: Option<u64>, undone: bool, w: i32, fonts: &mut Fonts) -> Changes {
    let mut words = in_short(did);
    if let Some(first) = words.get(..1).map(str::to_ascii_uppercase) {
        words.replace_range(..1, &first);
    }
    if undone {
        words.insert_str(0, "Undone: ");
    }
    let w = w - undo_width(fonts) - 28;
    let lines = wrap_well(fonts, Style::CAPTION, &words, w, false);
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
    // The pill right below it has a shadow too.
    c.glass(b.at, 20, if t.light { 136 } else { 256 }, t);
    let empty = if b.shown < 256 { c.read(b.at) } else { Vec::new() };
    c.clipped(b.at, |c| {
        draw_words(b, c, fonts, t);
        b.lit.iter().for_each(|l| draw_light(l, c, t));
    });
    if b.shown < 256 {
        let full = c.read(b.at);
        c.fade(b.at, b.at, &empty, &full, b.shown);
    }
    if let Some(r) = b.pick {
        draw_ring(r, c, t);
    }
    if b.visible < 256 {
        let after = c.read(area);
        c.fade(area, area, &before, &after, b.visible);
    }
}

fn draw_words(b: &Bubble, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
    let line_h = Style::BODY.line_height();
    let Words { said, color, hint, problem, .. } = &b.words;
    let (left, top) = (b.from.0 + 18, b.from.1 + 10);
    for (i, l) in said.iter().enumerate() {
        c.text(fonts, Style::BODY, left, top + i as i32 * line_h, *color, l);
    }
    let below = top + b.words.height() - hint.len() as i32 * line_h;
    for (i, l) in hint.iter().enumerate() {
        c.text(fonts, Style::BODY, left, below + i as i32 * line_h, t.text, l);
    }
    for (r, offer) in &b.offers {
        let ask = offer.stands_out();
        if ask {
            c.rounded(*r, CHIP / 2, t.control);
        }
        // On its own, what isn't in a shape lines up with the words.
        let x = if ask || r.x > left { r.x + 13 } else { r.x };
        c.text(fonts, Style::BODY, x, r.y + 5, if ask { t.text } else { t.muted }, offer.label());
        if matches!(offer, Offer::Link(..)) {
            c.fill(Rect::new(x, r.y + 25, fonts.width(Style::BODY, offer.label()), 1), t.muted);
        }
    }
    if let Some(r) = b.undo {
        draw_undo(r, c, fonts, t);
    }
    if *problem {
        // Above its middle, whatever else is there.
        let right = b.at.x + b.at.w;
        c.icon(fonts, "x", Rect::new(right - 8 - CLOSE + 6, b.from.1 + 12, 16, 16), t.muted);
    }
}
