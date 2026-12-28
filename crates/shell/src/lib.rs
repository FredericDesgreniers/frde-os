//! The screen: turns keys and clicks into commands, and state into pixels.
//! It holds only what is fine to lose in a restart, such as half-typed text.
//!
//! The page fills the screen. Generated views are clipped to it, and the agent
//! is drawn after it, so the status line and the pill always show what is
//! really going on.
//!
//! Owns: the backdrop, the status line, the agent's layer, the system's own pages, which cards light up, and turning input into commands.
//! Never: changes state itself, holds anything that matters after a restart, or draws a page without the components in `ui`.
//! Instead: state and rules go in `harness`, components, colors and effects of light in `ui`, input devices in `kernel`.
//! Distrusts: the views it shows, and every key and click.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod agent;
mod apps;
mod demo;
mod ease;
mod edit;
mod hand;
mod history;
mod pages;
mod words;

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use agent::{nearest, Agent, Offer, Talk, Touch, FOOT, PACE, PILL_MIDDLE};
use apps::Shown;
pub use demo::{Demo, Outside};
use ease::Ease;
pub use edit::{Edit, To};
use fos_harness::{date, Command, Effect, EffectState, Live, Past, State, Tour, Web, When};
use fos_ui::{fill_action, layout_scrolled, wallpaper, Canvas, Fonts, Hit, InputLine, Node, Rect, Scene, Selection, Style, Target, Theme};
use hand::{Glow, Hand, Lit, On};
use history::{History, Look};
use pages::built_in_page;
pub use words::{Read, Role};
use serde_json::Value;

/// Height of the status line.
const TOP: i32 = 48;
/// The room above a page without a title.
const BARE: i32 = 12;
/// How far the ring around what has the focus stands out.
const RING: i32 = 5;
const PAD: i32 = 24;
/// Time in which a scroll covers about two thirds of what is left.
const GLIDE_MS: i64 = 45;
/// How the light fades from what the agent changed.
const TOUCH_MS: i64 = 500;
/// How a page comes in, and from how far below. One to go back to comes from above.
const ARRIVE_MS: i64 = 90;
const ARRIVE: i32 = 18;
/// What is said stays at least this long after someone was on it.
pub(crate) const LINGER_MS: u64 = 2000;
/// How long the bar shows how far a page is scrolled, and how a page that is pulled past its end comes back.
const BAR_MS: u64 = 900;
const BAR_W: i32 = 10;
const PULL_MS: i64 = 90;
/// What is just beside something to press still counts, up to this size: a finger is no pointer.
const TOUCH: i32 = 44;
/// How wide Home is, and pages of text.
const PAGE: i32 = 1080;
const READING: i32 = 720;
/// How the room lights up while the agent works.
const GLOW_MS: i64 = 220;
/// How long what was pressed stays lit, and how fast what the pointer is on lights up.
const PRESS_MS: i64 = 140;
const HOVER_MS: i64 = 50;
/// How strong those lights are, of 256.
const OVER: i32 = 13;
const PRESSED: i32 = 34;
/// Less than this is a finger or a touchpad, which things follow at once. More is a wheel.
const HELD: u32 = 50;
/// Two clicks within this time select a word.
const DOUBLE_MS: u64 = 400;
/// How long the caret stays, and then how long it's gone.
const BLINK_MS: u64 = 530;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Tab,
    BackTab,
    Esc,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    F(u8),
    /// For the text that is being typed.
    Edit(Edit),
    /// The key that always reaches the agent.
    Agent,
}

/// What the user asked for, and whether it came through a view an agent wrote.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    User(Command),
    View { name: String, action: Value },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status<'a> {
    /// False when running from memory because there's no usable disk.
    pub durable: bool,
    /// What the agent is saying, while its answer is still coming.
    pub saying: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Files,
    History,
    Help,
    /// About the demo that this machine is.
    About,
    /// One file's contents.
    Show(String),
    View(String),
}

impl Page {
    fn name(&self) -> &str {
        match self {
            Page::Home => "Home",
            Page::Files => "Files",
            Page::History => "History",
            Page::Help => "Help",
            Page::About => "About this demo",
            Page::Show(name) | Page::View(name) => name,
        }
    }
}

/// What has the focus and isn't on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Own {
    /// The way back.
    Back,
    /// What needs an answer.
    Settle,
    /// One of the agent's own buttons.
    Agent(usize),
}

pub struct Shell {
    /// Which of the machine's screens this is.
    screen: u64,
    prompt: String,
    /// What is selected in the prompt.
    marked: Selection,
    page: Page,
    /// Index into the page's hits. `None` means the prompt has focus.
    focus: Option<usize>,
    /// Where what had the focus was, if it's gone. The next Tab goes on from there.
    gone: Option<usize>,
    /// What has it instead that isn't on the page.
    pick: Option<Own>,
    fields: BTreeMap<String, String>,
    /// What is selected in the input that has the focus.
    field_marked: Selection,
    /// The last text copied or cut.
    clip: Option<String>,
    /// Where in a text the last click was, and how long ago.
    clicked: Option<(Option<usize>, usize)>,
    clicked_ms: u64,
    /// How long ago the caret last had a reason to stay in sight.
    caret_ms: u64,
    scroll: Ease,
    /// How far a finger pulls the page past its end.
    pull: Ease,
    /// Where pages were scrolled to when someone left them.
    left_at: Vec<(Page, i32)>,
    /// How well the bar shows that says how far the page is scrolled, and since when it stood still.
    bar: Ease,
    still_ms: u64,
    /// The hand holds the knob of History's timeline, and was here.
    sliding: Option<i32>,
    /// How far it was moved since the last picture, and how long the line is.
    slid: Option<(i32, i64)>,
    /// Nothing should fly around, because it makes some people sick.
    calm: bool,
    /// For someone who wants no motion: the picture from before the conversation came or went, and
    /// how much of the new one there is.
    fades: Option<(Vec<u32>, Ease)>,
    was_open: bool,
    /// What the page before this one looked like, while this one comes in, and from where it comes.
    before: Vec<u32>,
    from: i32,
    /// The way back, in the status line.
    back: Rect,
    /// Where something needs an answer.
    settle: Rect,
    /// How far each box on the page that scrolls is, by its place in `Scene::scrolls`.
    scrolled: BTreeMap<usize, (i32, i32)>,
    /// The box that the pointer drags along, and where it was.
    held: Option<(usize, (i32, i32))>,
    /// Where the pointer is, if there is one.
    pointer: Option<(i32, i32)>,
    /// What it's on, and what was just pressed: how lit they are, up to 256.
    over: Lit,
    pressed: Lit,
    /// What `over_page` was at the last step, and so what is drawn. What the agent says finds its
    /// place only after the page is drawn, and drawing twice has to look the same.
    over_was: i32,
    hand: Hand,
    /// How much a phone's keyboard covers at the bottom, on its way as the keyboard is.
    covered: Ease,
    seen_open: u64,
    /// The opening that we said has ended. Elsewhere, it takes a while until the state shows that.
    left: Option<u64>,
    /// Whether we said that the tour has ended, which takes as long.
    toured: bool,
    notice: Option<String>,
    /// For how much longer that is said.
    notice_ms: u64,
    agent: Agent,
    /// How strongly the agent's light shines, up to 256.
    glow: Ease,
    /// The cards an agent just changed, and how much they still glow.
    touched: Vec<usize>,
    touch: Ease,
    /// How far the page has come in since it was opened, up to 256.
    arrived: Ease,
    /// The last event when we last looked for changes.
    noticed: u64,
    /// The wallpaper with its theme, size and scale, and the page drawn on it.
    wall: (String, (Rect, i32), Vec<u32>),
    drawn: Vec<u32>,
    /// What `drawn` shows of the light in the room, the touched cards, the scroll, the page coming
    /// in, what a keyboard covers, and the bar.
    look: [i32; 7],
    /// The same for what is lit.
    lit: [Glow; 2],
    /// What in the line at the top has the focus.
    ringed: Option<Own>,
    /// The part of `drawn` that has to be painted again.
    stale: Rect,
    line: Vec<Word>,
    scene: Scene,
    /// The page `scene` was laid out for: clicks act on what was on screen.
    scene_page: Page,
    content: Rect,
    /// The app on screen, if the page is one, and what it last showed.
    app: Option<Shown>,
    tree: Node,
    /// Typing goes to the app instead of the prompt.
    playing: bool,
    history: History,
    demo: Option<Demo>,
    /// Whether someone new has seen that it's a demo.
    welcomed: bool,
    outside: Option<Outside>,
}

impl Shell {
    /// The machine's own screen.
    pub fn new(state: &State) -> Self {
        Self::on(0, state)
    }

    pub fn on(screen: u64, state: &State) -> Self {
        let page = state.open_on(screen).map_or(Page::Home, |v| Page::View(v.into()));
        Shell {
            screen,
            prompt: String::new(),
            marked: Selection::default(),
            page: page.clone(),
            focus: None,
            gone: None,
            pick: None,
            fields: BTreeMap::new(),
            field_marked: Selection::default(),
            clip: None,
            clicked: None,
            clicked_ms: 0,
            caret_ms: 0,
            scroll: Ease::default(),
            pull: Ease::default(),
            left_at: Vec::new(),
            bar: Ease::default(),
            still_ms: 0,
            sliding: None,
            slid: None,
            calm: false,
            fades: None,
            was_open: false,
            before: Vec::new(),
            from: ARRIVE,
            back: Rect::default(),
            settle: Rect::default(),
            scrolled: BTreeMap::new(),
            held: None,
            pointer: None,
            over: Lit::default(),
            pressed: Lit::default(),
            over_was: 0,
            hand: Hand::default(),
            covered: Ease::default(),
            seen_open: opened_at(state, screen),
            left: None,
            toured: false,
            notice: None,
            notice_ms: 0,
            agent: Agent::new(state),
            glow: Ease::default(),
            touched: Vec::new(),
            touch: Ease::default(),
            arrived: Ease::rest(256),
            noticed: state.events,
            wall: Default::default(),
            drawn: Vec::new(),
            look: Default::default(),
            lit: Default::default(),
            ringed: None,
            stale: Rect::default(),
            line: Vec::new(),
            scene: Scene::default(),
            scene_page: page,
            content: Rect::default(),
            app: None,
            playing: false,
            history: History::default(),
            tree: Node::Divider,
            demo: None,
            welcomed: true,
            outside: None,
        }
    }

    /// This machine is a demo, and says so.
    pub fn demo(self, demo: Demo) -> Self {
        Shell { demo: Some(demo), welcomed: false, ..self }
    }

    /// The page around this demo can connect a Google account, so offer that.
    pub fn can_connect(&mut self) {
        if let Some(demo) = &mut self.demo {
            demo.can_connect = true;
        }
    }

    /// What was asked of the web page around this since the last time.
    pub fn take_outside(&mut self) -> Option<Outside> {
        self.outside.take()
    }

    pub fn notify(&mut self, text: String) {
        // Time to read it.
        self.notice_ms = 5000 + 70 * text.len() as u64;
        self.notice = Some(text);
    }

    /// Whether things should get where they go at once, for people who get sick from motion.
    pub fn calm(&mut self, calm: bool) {
        self.calm = calm;
    }

    /// Go on as this screen, on a machine that may not have heard what we last told it.
    pub fn move_to(&mut self, screen: u64) {
        (self.screen, self.left, self.toured) = (screen, None, false);
    }

    /// What pressing Enter would do, if a button has the focus.
    pub fn focused(&self) -> Option<&Value> {
        match &self.scene.hits.get(self.focus?)?.target {
            Target::Button { action, .. } | Target::Canvas { action, .. } => Some(action),
            Target::Input { .. } => None,
        }
    }

    /// The event that the history page is at, if it's in the past.
    pub fn moment(&self) -> Option<u64> {
        self.history.state().map(|s| s.events)
    }

    /// Fetch what the history page wants to show. True if there's something new to draw.
    pub fn recall(&mut self, all: &mut dyn Past) -> bool {
        self.history.recall(all, self.screen)
    }

    fn show(&mut self, page: Page) {
        if page == Page::History || self.page == Page::History {
            self.history.see(Look::Now);
        }
        self.scroll.arrive();
        if self.page != page {
            self.fields.clear();
            let deep = |p: &Page| match p {
                Page::Home => 0,
                Page::Show(_) => 2,
                _ => 1,
            };
            let back = deep(&page) < deep(&self.page);
            self.from = if back { -ARRIVE } else { ARRIVE };
            self.left_at.retain(|(p, _)| *p != self.page);
            if !back {
                self.left_at.push((self.page.clone(), self.scroll.get()));
            }
            self.left_at.drain(..self.left_at.len().saturating_sub(4));
            // Going back, it's as someone left it.
            let was = self.left_at.iter().find(|(p, _)| back && *p == page).map_or(0, |(_, at)| *at);
            self.scroll = Ease::rest(was);
        }
        self.welcomed |= page == Page::About;
        self.page = page;
        (self.focus, self.pick, self.sliding) = (None, None, None);
        (self.pull, self.bar) = Default::default();
        self.scrolled.clear();
        self.held = None;
        (self.over, self.pressed) = Default::default();
    }

    /// Follow changes in state, such as an agent opening a view.
    fn sync(&mut self, state: &State) {
        self.agent.listen(state);
        if opened_at(state, self.screen) != self.seen_open {
            self.seen_open = opened_at(state, self.screen);
            match state.open_on(self.screen) {
                Some(v) => self.show(Page::View(v.into())),
                None if matches!(self.page, Page::View(_)) => self.show(Page::Home),
                None => {}
            }
        }
        if matches!(&self.page, Page::View(v) if !state.views.contains_key(v)) {
            self.show(Page::Home);
        }
        let view = match &self.page {
            Page::View(name) => state.views.get(name).filter(|v| v.is_app()).map(|v| (name, v)),
            _ => None,
        };
        let Some((name, view)) = view else {
            (self.app, self.playing) = (None, false);
            return;
        };
        if !self.app.as_ref().is_some_and(|a| a.is(name, view)) {
            let app = Shown::new(name, view, state);
            self.playing = self.prompt.is_empty() && app.wants_keys();
            self.app = Some(app);
        }
        if let Some(app) = &mut self.app {
            app.sync(view);
            self.playing &= app.wants_keys();
        }
    }

    /// Go to a page because the user asked. Which view is open is part of the
    /// system's state, so that takes a command.
    fn go(&mut self, page: Page) -> Option<Intent> {
        self.agent.set_open(false);
        if let Page::View(name) = page {
            return Some(Intent::User(Command::ViewOpen { name, screen: None }));
        }
        if self.page == page {
            // Whoever is there already wants to see where it begins.
            self.scroll.aim(0);
        }
        self.show(page);
        None
    }

    /// The page above this one, and what it's called.
    fn above(&self) -> Option<(Page, &'static str)> {
        match self.page {
            Page::Home => None,
            Page::Show(_) => Some((Page::Files, "Files")),
            _ => Some((Page::Home, "Home")),
        }
    }

    /// Tell the system when the view it thinks is open has left the screen, or
    /// when the conversation has come up that the tour ends with.
    pub fn left(&mut self, state: &State) -> Option<Command> {
        self.sync(state);
        self.toured &= state.tour == Some(Tour::Look);
        if state.tour == Some(Tour::Look) && self.agent.is_open() && !self.toured {
            self.toured = true;
            return Some(Command::Tour { on: false });
        }
        let away = state.open_on(self.screen).is_some() && !matches!(self.page, Page::View(_));
        if !away || self.left == Some(self.seen_open) {
            return None;
        }
        self.left = Some(self.seen_open);
        Some(Command::ViewClose { screen: None })
    }

    /// Give a key to the app, if it's for it.
    fn play(&mut self, key: Key) -> Option<Intent> {
        // Once you're typing to the agent, the arrows are for that.
        let free = self.focus.is_none() && self.pick.is_none() && !self.agent.is_open() && (self.playing || self.prompt.is_empty());
        let app = self.app.as_ref().filter(|a| a.wants_keys() && free)?;
        let mut letter = [0; 4];
        let key = match key {
            Key::Up => "ArrowUp",
            Key::Down => "ArrowDown",
            Key::Left | Key::Edit(Edit::Select(To::Left)) => "ArrowLeft",
            Key::Right | Key::Edit(Edit::Select(To::Right)) => "ArrowRight",
            Key::Char(c) if self.playing => c.encode_utf8(&mut letter),
            Key::Enter if self.playing => "Enter",
            Key::Backspace if self.playing => "Backspace",
            _ => return None,
        };
        Some(Intent::User(Command::AppKey { name: app.name.clone(), key: key.to_string() }))
    }

    pub fn key(&mut self, key: Key, state: &State) -> Option<Intent> {
        self.sync(state);
        self.caret_ms = 0;
        if let Some(i) = self.play(key) {
            return Some(i);
        }
        match key {
            Key::Agent if self.focus.is_none() && self.pick.is_none() && !self.playing => self.agent.set_open(!self.agent.is_open()),
            Key::Agent => {
                (self.focus, self.pick) = (None, None);
                self.playing = false;
            }
            Key::Esc if self.agent.is_open() => {
                self.pick = None;
                self.agent.set_open(false);
            }
            Key::Esc => {
                self.agent.hush();
                (self.focus, self.pick) = (None, None);
                self.playing = false;
                self.notice = None;
            }
            Key::Tab | Key::BackTab => {
                // First the page, then what is at the top, then the agent's buttons, and then the prompt again.
                let open = self.agent.is_open();
                let mut stops: Vec<Result<usize, Own>> = (0..if open { 0 } else { self.scene.hits.len() }).map(Ok).collect();
                let line = [(Own::Back, self.back), (Own::Settle, self.settle)];
                stops.extend(line.iter().filter(|(_, r)| !open && r.w > 0).map(|(own, _)| Err(*own)));
                stops.extend((0..self.agent.buttons().len()).map(|i| Err(Own::Agent(i))));
                let now = self.focus.map(Ok).or(self.pick.map(Err));
                let gone = self.gone.take().filter(|_| now.is_none() && !open);
                let next = match (now.and_then(|n| stops.iter().position(|s| *s == n)), key == Key::Tab) {
                    (None, true) if gone.is_some() => gone.and_then(|i| stops.get(i)),
                    (None, false) if gone.is_some() => gone.and_then(|i| i.checked_sub(1)).and_then(|i| stops.get(i)),
                    (None, true) => stops.first(),
                    (None, false) => stops.last(),
                    (Some(i), true) => stops.get(i + 1),
                    (Some(i), false) => i.checked_sub(1).and_then(|i| stops.get(i)),
                };
                self.focus = next.and_then(|n| n.ok());
                self.pick = next.and_then(|n| n.err());
                // Typing replaces what was in it.
                self.field_marked = Selection::ALL;
                self.reveal_focus();
            }
            Key::Up if self.move_line(-1) => {}
            Key::Down if self.move_line(1) => {}
            Key::Up => self.scroll_by(-60),
            Key::Down => self.scroll_by(60),
            Key::PageUp => self.scroll_by(-self.one_page()),
            Key::PageDown => self.scroll_by(self.one_page()),
            Key::Edit(Edit::Move(To::Start)) if self.nothing_to_edit() => self.scroll_by(i32::MIN / 2),
            Key::Edit(Edit::Move(To::End)) if self.nothing_to_edit() => self.scroll_by(i32::MAX / 2),
            Key::F(1) => return self.go(Page::Home),
            Key::F(2) => return self.go(Page::Files),
            Key::F(3) => return self.go(Page::History),
            Key::F(4) => return self.go(Page::Help),
            Key::F(_) => {}
            Key::Left if self.walks_through_time() => self.history.see(Look::Earlier),
            Key::Right if self.walks_through_time() => self.history.see(Look::Later),
            Key::Left => self.edit(Edit::Move(To::Left)),
            Key::Right => self.edit(Edit::Move(To::Right)),
            Key::Char(' ') if self.on_button() => return self.enter(state),
            Key::Char(c) => self.edit(Edit::Insert(c)),
            Key::Backspace => self.edit(Edit::Erase(To::Left)),
            Key::Edit(edit) => self.edit(edit),
            Key::Enter if self.long_input().is_some() => self.edit(Edit::Insert('\n')),
            Key::Enter => return self.enter(state),
        }
        None
    }

    /// The lines on screen of the input that has the focus, if there can be more than one.
    fn long_input(&self) -> Option<&[InputLine]> {
        match &self.scene.hits.get(self.focus?)?.target {
            Target::Input { name, lines, .. } => {
                let mut long = false;
                self.tree.walk(&mut |n| long |= matches!(n, Node::Input { name: other, lines, .. } if other == name && *lines > 1));
                long.then_some(lines)
            }
            _ => None,
        }
    }

    /// Move the caret a line up or down, in an input that has more than one.
    fn move_line(&mut self, by: i32) -> bool {
        let Some(lines) = self.long_input() else { return false };
        let caret = self.field_marked.caret;
        let on = lines.iter().rposition(|l| l.stops.iter().any(|s| s.0 == caret)).unwrap_or(0);
        let x = lines.get(on).and_then(|l| l.stops.iter().find(|s| s.0 == caret)).map_or(0, |s| s.1);
        let to = match (lines.get((on as i32 + by).max(0) as usize), on as i32 + by) {
            (Some(l), 0..) => Edit::Move(To::At(nearest(&l.stops, x))),
            // Beyond what shows, one step brings the next line into sight.
            (_, ..0) => Edit::Move(To::Left),
            _ => Edit::Move(To::Right),
        };
        self.edit(to);
        true
    }

    /// Whether the arrows are for the History page, and not for text that is being typed.
    fn walks_through_time(&self) -> bool {
        let typing = match self.focus.and_then(|i| self.scene.hits.get(i)) {
            Some(hit) => matches!(hit.target, Target::Input { .. }),
            None => !self.prompt.is_empty(),
        };
        self.page == Page::History && !self.agent.is_open() && !typing
    }

    /// As much as can be seen at once, less a little to go on from.
    fn one_page(&self) -> i32 {
        (self.content.h - self.covered.target() - FOOT - 40).max(100)
    }

    /// There is no text for a caret to go to the start or the end of.
    fn nothing_to_edit(&self) -> bool {
        self.on_button() || self.focus.is_none() && self.prompt.is_empty()
    }

    fn on_button(&self) -> bool {
        self.pick.is_some() || self.focus.and_then(|i| self.scene.hits.get(i)).is_some_and(|h| !matches!(h.target, Target::Input { .. }))
    }

    fn edit(&mut self, edit: Edit) {
        // A button has no use for letters, so they are for the agent.
        if matches!(edit, Edit::Insert(_)) && self.on_button() {
            self.focus = None;
        }
        self.pick = None;
        let Some(i) = self.focus else {
            return edit::apply(edit, &mut self.prompt, &mut self.marked, &mut self.clip);
        };
        if let Some(Target::Input { name, value, .. }) = self.scene.hits.get(i).map(|h| &h.target) {
            let old = self.fields.get(name).unwrap_or(value);
            let mut text = old.clone();
            edit::apply(edit, &mut text, &mut self.field_marked, &mut self.clip);
            if text != *old {
                self.fields.insert(name.clone(), text);
            }
        }
    }

    /// The text that was copied or cut since the last time, for a clipboard outside.
    pub fn take_copied(&mut self) -> Option<String> {
        self.clip.take()
    }

    fn enter(&mut self, state: &State) -> Option<Intent> {
        if let Some(own) = self.pick.take() {
            return self.press_own(own, state);
        }
        let Some(i) = self.focus else { return self.send(state) };
        if !matches!(self.scene.hits.get(i).map(|h| &h.target), Some(Target::Input { .. })) {
            return self.press(i, None, state);
        }
        // Done with this one: on to the next, or to the button that all of it is for.
        let next = self.after(i)?;
        if matches!(self.scene.hits[next].target, Target::Input { .. }) {
            (self.focus, self.field_marked) = (Some(next), Selection::ALL);
            self.reveal_focus();
            return None;
        }
        self.press(next, None, state)
    }

    fn press_own(&mut self, own: Own, state: &State) -> Option<Intent> {
        match own {
            Own::Back => self.above().and_then(|(page, _)| self.go(page)),
            Own::Settle => self.go(Page::Home),
            Own::Agent(i) => self.agent.buttons().into_iter().nth(i).and_then(|(_, touch)| self.touch(touch, state)),
        }
    }

    /// One step back, as someone asks for with a gesture or a button outside of this screen.
    pub fn back(&mut self) -> Option<Intent> {
        if self.agent.is_open() {
            self.agent.set_open(false);
            return None;
        }
        self.above().and_then(|(page, _)| self.go(page))
    }

    /// How many of those steps there are.
    pub fn depth(&self) -> usize {
        let page = match self.page {
            Page::Home => 0,
            Page::Show(_) => 2,
            _ => 1,
        };
        page + self.agent.is_open() as usize
    }

    /// What Enter goes on to from an input: the next one, or else the main button after it.
    /// Without one of those, only a button right beside the only input is certain.
    fn after(&self, i: usize) -> Option<usize> {
        let hits = &self.scene.hits;
        let input = |h: &Hit| matches!(h.target, Target::Input { .. });
        if hits.get(i + 1).is_some_and(input) {
            return Some(i + 1);
        }
        let main = hits.iter().skip(i + 1).take_while(|h| !input(h)).position(|h| matches!(h.target, Target::Button { main: true, .. }));
        let beside = |h: &&Hit| matches!(h.target, Target::Button { .. }) && h.rect.y < hits[i].rect.y + hits[i].rect.h && hits[i].rect.y < h.rect.y + h.rect.h;
        let only = hits.iter().filter(|h| input(h)).count() == 1 && hits.get(i + 1).is_some_and(|h| beside(&h));
        main.map(|n| i + 1 + n).or(only.then_some(i + 1))
    }

    fn send(&mut self, state: &State) -> Option<Intent> {
        let text = core::mem::take(&mut self.prompt);
        self.say(&text, state)
    }

    /// As if the user had typed this and pressed Enter. What they were typing stays.
    fn say(&mut self, text: &str, state: &State) -> Option<Intent> {
        self.notice = None;
        self.caret_ms = 0;
        self.agent.hush();
        self.agent.scroll.aim(0);
        if !text.trim().is_empty() {
            // What comes of it shows on the screen.
            self.agent.set_open(false);
        }
        self.typed(text.trim(), state)
    }

    /// The page with this name, however it's capitalised.
    fn named(&self, name: &str, state: &State) -> Option<Page> {
        let view = state.views.keys().find(|v| v.eq_ignore_ascii_case(name));
        view.map(|v| Page::View(v.clone())).or(match name.to_ascii_lowercase().as_str() {
            "home" => Some(Page::Home),
            "files" => Some(Page::Files),
            "history" | "events" => Some(Page::History),
            "help" => Some(Page::Help),
            "about" if self.demo.is_some() => Some(Page::About),
            _ => None,
        })
    }

    /// On our own pages, a suggestion goes to the prompt first, where everything is asked.
    fn suggested<'a>(&self, action: &'a Value) -> Option<&'a str> {
        action["suggest"].as_str().filter(|_| matches!(self.scene_page, Page::Home | Page::Help))
    }

    /// Put this in the prompt, to be sent or changed.
    fn suggest(&mut self, text: &str) {
        self.agent.set_open(false);
        self.agent.hush();
        self.welcomed = true;
        self.prompt = text.into();
        self.marked = Selection::at(text.len());
        (self.focus, self.pick, self.playing, self.notice, self.caret_ms) = (None, None, false, None, 0);
    }

    /// Show someone around, starting at Home.
    fn tour(&mut self) -> Option<Intent> {
        self.agent.set_open(false);
        self.show(Page::Home);
        Some(Intent::User(Command::Tour { on: true }))
    }

    /// The name of a page goes there. Lines starting with `/` run commands
    /// directly, so everything still works without a model.
    fn typed(&mut self, text: &str, state: &State) -> Option<Intent> {
        let Some(line) = text.strip_prefix('/') else {
            if let Some(page) = self.named(text, state) {
                return self.go(page);
            }
            if text.eq_ignore_ascii_case("tour") {
                return self.tour();
            }
            return (!text.is_empty()).then(|| Intent::User(Command::Prompt { text: text.into() }));
        };
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let pair = || rest.split_once(' ').map(|(a, b)| (a.to_string(), b.trim().to_string()));
        let command = match word {
            "home" | "files" | "history" | "events" | "help" => {
                let page = match word {
                    "home" => Page::Home,
                    "files" => Page::Files,
                    "history" | "events" => Page::History,
                    _ => Page::Help,
                };
                return self.go(page);
            }
            "tour" => return self.tour(),
            "about" if self.demo.is_some() => return self.go(Page::About),
            "write" => pair().map(|(path, content)| Command::FileWrite { path, content }),
            "rm" if !rest.is_empty() => Some(Command::FileDelete { path: rest.into() }),
            "mv" => pair().map(|(path, to)| Command::FileMove { path, to }),
            "erase" if !rest.is_empty() => Some(Command::FileErase { path: rest.into() }),
            "undo" => Some(Command::Undo { turn: None }),
            "back" => rest.parse().ok().map(|secs| Command::Rewind {
                point: When { ago: Some(secs), ..Default::default() },
                file: None,
                view: None,
            }),
            "show" if !rest.is_empty() => {
                return self.go(Page::Show(rest.into()));
            }
            "get" if !rest.is_empty() => {
                let (url, path) = rest.split_once(' ').unwrap_or((rest, ""));
                // Without a name, use the address itself.
                let name = url.rsplit("://").next().unwrap_or(url).trim_end_matches('/');
                let path: String = if path.is_empty() { name } else { path.trim() }.chars().take(100).collect();
                self.show(Page::Show(path.clone()));
                Some(Command::Web(Web { method: "GET".into(), url: url.into(), save: Some(path), ..Default::default() }))
            }
            "stop" => {
                let turn = state.turns.keys().next_back().copied();
                if turn.is_none() {
                    self.notify("Nothing is running.".into());
                    return None;
                }
                turn.map(|turn| Command::CancelTurn { turn })
            }
            "timer" => pair().and_then(|(s, label)| Some(Command::TimerSet { secs: s.parse().ok()?, label })),
            "install" if !rest.is_empty() => Some(Command::AppInstall { name: rest.into() }),
            "open" if !rest.is_empty() => Some(Command::ViewOpen { name: rest.into(), screen: None }),
            "send" => pair().map(|(to, body)| Command::MessageSend { to, body }),
            "theme" if !rest.is_empty() => Some(Command::ThemeSet { name: rest.into() }),
            "reboot" => Some(Command::Power { reboot: true }),
            "off" => Some(Command::Power { reboot: false }),
            _ => None,
        };
        if command.is_none() {
            self.notify(format!("There's no command like \"/{line}\". Help has a list of them."));
        }
        command.map(Intent::User)
    }

    /// `at` is where on the control the pointer was.
    fn press(&mut self, i: usize, at: Option<(i32, i32)>, state: &State) -> Option<Intent> {
        let hit = self.scene.hits.get(i)?;
        if matches!(hit.target, Target::Button { .. }) {
            self.pressed = Lit { on: On::Page, rect: hit.rect, radius: hit.radius, much: Ease::rest(256) };
            self.pressed.much.aim(0);
        }
        let place = match &hit.target {
            Target::Canvas { scale, .. } => {
                let (x, y) = at.unwrap_or((hit.rect.w / 2, hit.rect.h / 2));
                Some((x * scale[0].0 / scale[0].1, y * scale[1].0 / scale[1].1))
            }
            _ => None,
        };
        match &hit.target {
            Target::Input { .. } => {
                self.focus = Some(i);
                None
            }
            Target::Button { action, .. } | Target::Canvas { action, .. } => {
                if state.tour.is_some() {
                    self.agent.read();
                }
                if let (Some(app), Page::View(name)) = (&self.app, &self.scene_page) {
                    if let Some(c) = app.press(&self.tree, action, &self.fields, place).filter(|_| app.name == *name) {
                        self.playing = app.wants_keys();
                        self.focus = self.focus.filter(|_| !self.playing);
                        self.fields.clear();
                        return Some(Intent::User(c));
                    }
                }
                if self.scene_page == Page::History {
                    let field = |name: &str| self.fields.get(name).cloned().unwrap_or_default();
                    if self.history.action(action, place, state.events, field) {
                        return None;
                    }
                    // After bringing something back, show how things are.
                    self.history.see(Look::Now);
                }
                if let Some(text) = self.suggested(action) {
                    let text = text.to_string();
                    self.suggest(&text);
                    return None;
                }
                match self.scene_page {
                    Page::Home | Page::Files if action["show"].is_string() => return self.go(Page::Show(action["show"].as_str()?.into())),
                    Page::Home if action["go"].is_string() => return self.named(action["go"].as_str()?, &State::default()).and_then(|p| self.go(p)),
                    Page::Home if action["about"] == true => return self.go(Page::About),
                    Page::About if action["home"] == true => return self.go(Page::Home),
                    Page::Home if action["connect"] == true => {
                        self.outside = Outside::from(action);
                        return None;
                    }
                    Page::About => {
                        self.outside = Outside::from(action);
                        return None;
                    }
                    _ => {}
                }
                let action = fill_action(action, &self.fields);
                self.fields.clear();
                match &self.scene_page {
                    Page::View(name) => Some(Intent::View { name: name.clone(), action }),
                    _ => serde_json::from_value(action).ok().map(Intent::User),
                }
            }
        }
    }

    pub fn click(&mut self, x: i32, y: i32, state: &State) -> Option<Intent> {
        self.sync(state);
        self.caret_ms = 0;
        let before = self.clicked.take();
        if core::mem::take(&mut self.hand.caught) {
            return None;
        }
        (self.held, self.sliding, self.pick) = (None, None, None);
        match self.agent.click(x, y) {
            Touch::Elsewhere if self.agent.is_open() => {
                self.agent.set_open(false);
                return None;
            }
            Touch::Elsewhere => {}
            Touch::Prompt => {
                (self.focus, self.playing) = (None, false);
                self.point(x, y);
                self.double(before);
                return None;
            }
            touch => {
                // Seen to be pressed, wherever that leads.
                if let Some((_, lit)) = self.aim(x, y) {
                    self.pressed = Lit { much: Ease::rest(256), ..lit };
                    self.pressed.much.aim(0);
                }
                return self.touch(touch, state);
            }
        }
        if self.settle.contains(x, y) {
            return self.go(Page::Home);
        }
        if let Some((page, _)) = self.above().filter(|_| self.back.contains(x, y)) {
            return self.go(page);
        }
        if self.content.contains(x, y) {
            let (px, py) = self.on_page(x, y);
            self.held = self.scrolls_at(x, y).last().map(|n| (n, (x, y)));
            // What is drawn last is on top.
            let Some(i) = self.hit_at(px, py) else {
                self.playing = self.app.as_ref().is_some_and(|a| a.wants_keys());
                self.focus = self.focus.filter(|_| !self.playing);
                return None;
            };
            let r = self.scene.hits[i].rect;
            self.sliding = self.line_at(x, y).map(|_| x);
            let intent = self.press(i, Some((px - r.x, py - r.y)), state);
            if matches!(self.scene.hits[i].target, Target::Input { .. }) {
                self.point(x, y);
                self.double(before);
            }
            return intent;
        }
        self.focus = None;
        self.playing = false;
        None
    }

    /// Where this place on the screen is on the page.
    fn on_page(&self, x: i32, y: i32) -> (i32, i32) {
        (x - self.content.x, y - self.content.y + self.scroll.get() + self.pull.get())
    }

    /// How wide History's timeline is, if that is here.
    fn line_at(&self, x: i32, y: i32) -> Option<i64> {
        let (x, y) = self.on_page(x, y);
        let line = |h: &&Hit| matches!(&h.target, Target::Canvas { action, .. } if action["see"] == "line") && h.rect.contains(x, y);
        self.scene.hits.iter().find(line).filter(|_| self.scene_page == Page::History).map(|h| h.rect.w as i64)
    }

    /// Press something of the agent's.
    fn touch(&mut self, touch: Touch, state: &State) -> Option<Intent> {
        match touch {
            Touch::Page(page) => return self.go(page),
            Touch::Undo(turn) => {
                self.agent.hush();
                return Some(Intent::User(Command::Undo { turn: Some(turn) }));
            }
            Touch::Offer(Offer::Try(text)) => {
                self.suggest(&text);
                return None;
            }
            Touch::Offer(Offer::EndTour) => return Some(Intent::User(Command::Tour { on: false })),
            Touch::Offer(Offer::Start) => {
                self.welcomed = true;
                return self.go(Page::Home);
            }
            Touch::Offer(Offer::Link(_, url)) => {
                self.outside = Some(Outside::Open(url.into()));
                return None;
            }
            Touch::Offer(Offer::About) => return self.go(Page::About),
            Touch::Send => {
                (self.focus, self.playing) = (None, false);
                return self.send(state);
            }
            touch @ (Touch::Prompt | Touch::Switch | Touch::Talk) => {
                self.focus = None;
                self.playing = false;
                if matches!(touch, Touch::Switch) {
                    self.agent.set_open(!self.agent.is_open());
                }
            }
            Touch::Stop => return state.turns.keys().next_back().map(|turn| Intent::User(Command::CancelTurn { turn: *turn })),
            Touch::Close => {
                self.agent.hush();
                self.notice = None;
            }
            Touch::Elsewhere => {}
        }
        None
    }

    /// The pointer is here now, or nowhere.
    pub fn hover(&mut self, at: Option<(i32, i32)>) {
        self.pointer = at;
        self.look_under();
    }

    /// The boxes that scroll here, from the outer to the inner one.
    fn scrolls_at(&self, x: i32, y: i32) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let (x, y) = self.on_page(x, y);
        self.scene.scrolls.iter().enumerate().filter(move |(_, s)| s.rect.contains(x, y) && s.most != (0, 0)).map(|(n, _)| n)
    }

    /// Scroll one of them. Returns whether it moved.
    fn scroll_box(&mut self, n: usize, (dx, dy): (i32, i32)) -> bool {
        let Some(s) = self.scene.scrolls.get(n) else { return false };
        // More than once between two pictures, it adds up.
        let now = self.scrolled.get(&n).copied().unwrap_or(s.at);
        let to = ((now.0.saturating_add(dx)).clamp(0, s.most.0), (now.1.saturating_add(dy)).clamp(0, s.most.1));
        self.scrolled.insert(n, to);
        to != now
    }

    /// A wheel, a touchpad or a finger moves what is here by this many pixels. What
    /// can't go any further leaves it to what is around it.
    pub fn pan(&mut self, x: i32, y: i32, dx: i32, dy: i32) {
        self.slides();
        let on_page = self.content.contains(x, y) && !self.agent.is_open() && !self.agent.covers(x, y);
        if let Some(width) = self.line_at(x, y).filter(|_| on_page && dx != 0) {
            self.slid = Some((self.slid.map_or(0, |s| s.0).saturating_sub(dx), width));
            return;
        }
        let boxes: Vec<usize> = if on_page { self.scrolls_at(x, y).rev().collect() } else { Vec::new() };
        if dx != 0 && !self.agent.pan_pages(x, y, dx) {
            boxes.iter().any(|n| self.scroll_box(*n, (dx, 0)));
        }
        if dy != 0 && !boxes.iter().any(|n| self.scroll_box(*n, (0, dy))) {
            self.scroll_by(dy);
        }
    }

    /// The pointer moved with its button down. If that began in a text, select up to
    /// here, and in a box that scrolls, take it along.
    pub fn drag(&mut self, x: i32, y: i32) {
        if self.holding(x, y) {
            return;
        }
        if let Some(from) = self.sliding {
            let width = self.scene.hits.iter().find_map(|h| matches!(&h.target, Target::Canvas { action, .. } if action["see"] == "line").then_some(h.rect.w as i64));
            self.slid = width.map(|w| (x.saturating_sub(from).saturating_add(self.slid.map_or(0, |s| s.0)), w));
            self.sliding = Some(x);
            return;
        }
        if let (None, Some((n, at))) = (self.clicked, self.held) {
            self.scroll_box(n, (at.0 - x, at.1 - y));
            self.held = Some((n, (x, y)));
        }
        if self.clicked.is_some() {
            let caret = self.place(x, y);
            self.marked_mut().caret = caret;
            self.caret_ms = 0;
        }
    }

    /// Put the caret where the pointer is.
    fn point(&mut self, x: i32, y: i32) {
        let place = self.place(x, y);
        *self.marked_mut() = Selection::at(place);
        self.clicked = Some((self.focus, place));
    }

    /// Select a word if the click before this one was in the same place.
    fn double(&mut self, before: Option<(Option<usize>, usize)>) {
        let since = core::mem::take(&mut self.clicked_ms);
        let Some((focus, place)) = self.clicked.filter(|_| since < DOUBLE_MS && before == self.clicked) else { return };
        let text = match focus.and_then(|i| self.scene.hits.get(i)).map(|h| &h.target) {
            Some(Target::Input { value, .. }) => value,
            _ => &self.prompt,
        };
        *self.marked_mut() = edit::word_at(text, place);
        // A hand that shakes a little shouldn't lose the word again.
        self.clicked = None;
    }

    fn marked_mut(&mut self) -> &mut Selection {
        if self.focus.is_some() { &mut self.field_marked } else { &mut self.marked }
    }

    /// The place nearest to the pointer, in the text that has the focus.
    fn place(&self, x: i32, y: i32) -> usize {
        let Some(i) = self.focus else { return self.agent.place(x, y) };
        match self.scene.hits.get(i) {
            Some(Hit { rect, target: Target::Input { lines, .. }, .. }) => {
                let y = self.on_page(x, y).1 - rect.y;
                let line = lines.iter().rev().find(|l| l.y <= y).or(lines.first());
                line.map_or(0, |l| nearest(&l.stops, x - self.content.x - rect.x))
            }
            _ => 0,
        }
    }

    /// Let `ms` milliseconds pass for everything that moves. True if something
    /// did, so that `draw_moved` has something to do.
    pub fn glide(&mut self, ms: u64) -> bool {
        self.clicked_ms = self.clicked_ms.saturating_add(ms);
        let agent = self.agent.step(ms, self.playing, self.calm) | self.fades.as_mut().is_some_and(|(_, there)| there.step(ms, ARRIVE_MS));
        // Whoever is on it may still be reading, or about to press.
        if self.on_bubble() {
            self.agent.linger(ms);
            if self.notice.is_some() {
                self.notice_ms = self.notice_ms.max(LINGER_MS).saturating_add(ms);
            }
        }
        let shown = self.caret_shown();
        self.caret_ms = self.caret_ms.saturating_add(ms);
        let blinked = self.typing() && shown != self.caret_shown();
        let read = self.notice.is_some() && self.notice_ms <= ms;
        self.notice_ms = self.notice_ms.saturating_sub(ms);
        if read {
            self.notice = None;
        }
        let (covered, scrolled) = if self.calm {
            (self.covered.arrive(), self.scroll.arrive() | self.pull.arrive())
        } else {
            (self.covered.spring(ms, PACE), self.scroll.step(ms, GLIDE_MS) | self.pull.spring(ms, PULL_MS))
        };
        let over = self.over_page();
        let over = core::mem::replace(&mut self.over_was, over) != over;
        if covered || over {
            self.keep_in_reach();
        }
        if scrolled || agent {
            self.look_under();
        }
        self.still_ms = if scrolled { 0 } else { self.still_ms.saturating_add(ms) };
        if self.still_ms > BAR_MS {
            self.bar.aim(0);
        }
        let lit = self.over.much.step(ms, HOVER_MS) | self.pressed.much.step(ms, PRESS_MS) | self.bar.step(ms, HOVER_MS);
        let waits = self.wait(ms);
        agent | over | waits | lit | blinked | read | covered | scrolled | self.glow.step(ms, GLOW_MS) | self.touch.step(ms, TOUCH_MS) | self.arrived.step(ms, ARRIVE_MS)
    }

    /// Whether there is a caret: keys go to the prompt or to an input.
    fn typing(&self) -> bool {
        match self.focus {
            Some(i) => matches!(self.scene.hits.get(i), Some(Hit { target: Target::Input { .. }, .. })),
            None => !self.playing && self.pick.is_none(),
        }
    }

    /// Where a click puts the caret in a text, as it was last drawn: the prompt,
    /// the inputs of the page, and what fills the prompt, which is then sent or
    /// changed. A phone shows its keyboard for these.
    pub fn texts(&self) -> Vec<Rect> {
        let mut texts = Vec::from(self.agent.prompt_at());
        if !self.agent.is_open() {
            texts.extend(self.agent.tries());
            let types = |h: &&Hit| match &h.target {
                Target::Input { .. } => true,
                Target::Button { action, .. } => self.suggested(action).is_some(),
                Target::Canvas { .. } => false,
            };
            texts.extend(self.scene.hits.iter().filter(types).flat_map(|h| self.agent.uncovered(self.on_screen(h.rect))));
        }
        texts.retain(|r| !r.is_empty());
        texts
    }

    /// Where the caret is, with the room that the line has after it. Nothing, if there is none.
    pub fn caret(&self) -> Rect {
        if !self.typing() {
            return Rect::default();
        }
        let Some(i) = self.focus else { return self.agent.caret_at(self.marked.caret) };
        let Some(Hit { rect, target: Target::Input { lines, .. }, .. }) = self.scene.hits.get(i) else { return Rect::default() };
        let caret = self.field_marked.caret;
        let line = lines.iter().rev().find(|l| l.stops.first().is_some_and(|s| s.0 <= caret)).or(lines.first());
        let Some(line) = line else { return Rect::default() };
        let x = line.stops.iter().find(|s| s.0 >= caret).or(line.stops.last()).map_or(0, |s| s.1);
        self.on_screen(Rect::new(rect.x + x, rect.y + line.y, (rect.w - x).max(0), Style::BODY.line_height()))
    }

    /// Whether what a finger scrolls is at its top, and at its end.
    pub fn ends(&self) -> (bool, bool) {
        if self.agent.is_open() {
            return self.agent.ends();
        }
        (self.scroll.target() <= 0, self.scroll.target() >= self.most_scroll(self.covered.target() + self.kept_free()))
    }

    fn caret_shown(&self) -> bool {
        (self.caret_ms / BLINK_MS).is_multiple_of(2)
    }

    /// The mouse wheel turned, by this many pixels.
    pub fn wheel(&mut self, d: i32) {
        self.scroll_by(d);
    }

    /// A keyboard on the screen covers this much of the bottom, or will in a
    /// moment. What is there moves along, and the picture keeps its size.
    pub fn cover(&mut self, height: i32) {
        if height != self.covered.target() {
            let opens = height > self.covered.target();
            self.covered.aim(height);
            self.keep_in_reach();
            if opens {
                self.reveal_focus();
            }
        }
    }

    /// How much earlier the page is gone at its foot, because something was said there. Half a
    /// line above what the agent says would only be in its way.
    fn over_page(&self) -> i32 {
        match self.agent.stands() {
            0 => 0,
            over => over + 8,
        }
    }

    /// How much of that stays until someone does something about it, so that
    /// the end of the page has to be able to come out from under it.
    fn kept_free(&self) -> i32 {
        if self.agent.stays() { self.agent.stood() + 8 } else { 0 }
    }

    /// How far the page scrolls when this much of it is covered.
    fn most_scroll(&self, covered: i32) -> i32 {
        (self.scene.height + FOOT + covered - self.content.h).max(0)
    }

    /// How high a screen has to be to show all of the page that was drawn last.
    pub fn full_height(&self) -> i32 {
        self.content.y + self.scene.height + FOOT
    }

    /// While a keyboard goes away, the end of the page comes down with it.
    fn keep_in_reach(&mut self) {
        let (now, then) = (self.covered.get() + self.over_page(), self.covered.target() + self.kept_free());
        self.scroll.clamp(0, self.most_scroll(now.max(then)));
        self.scroll.aim(self.scroll.target().min(self.most_scroll(then)));
    }

    fn reveal_focus(&mut self) {
        if let Some(h) = self.focus.and_then(|i| self.scene.hits.get(i)).cloned() {
            let mut rect = h.rect;
            if let Some((n, r, s)) = h.inside.and_then(|(n, r)| Some((n, r, *self.scene.scrolls.get(n)?))) {
                let to = |at: i32, room: i32, from: i32, size: i32| if from < at { from - 12 } else if from + size > at + room { (from + size + 12 - room).min(from) } else { at };
                let now = self.scrolled.get(&n).copied().unwrap_or(s.at);
                self.scroll_box(n, (to(now.0, s.rect.w, r.x, r.w) - now.0, to(now.1, s.rect.h, r.y, r.h) - now.1));
                if rect.is_empty() {
                    rect = s.rect;
                }
            }
            let h = Hit { rect, ..h };
            let (at, room) = (self.scroll.target(), self.content.h - self.covered.target() - self.kept_free() - FOOT);
            if h.rect.y < at {
                self.scroll.aim((h.rect.y - 12).max(0));
            } else if h.rect.y + h.rect.h > at + room {
                self.scroll.aim(h.rect.y + h.rect.h + 12 - room);
            }
        }
    }

    /// Draw what is new since the last time, on the same canvas. Returns the
    /// part of the screen that may have changed.
    pub fn draw(&mut self, state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts) -> Rect {
        self.sync(state);
        let t = Theme::named(&state.theme);
        if self.wall.0 != state.theme || self.wall.1 != (c.size, c.scale()) {
            self.wall = (state.theme.clone(), (c.size, c.scale()), wallpaper(&t, c.size.w * c.scale(), c.size.h * c.scale()));
            self.forget();
        }
        self.agent.hear(status.saying);
        let above = self.above().map(|(_, name)| name);
        let (line, back, settle) = status_line(state, now, status, above, c.size.w, fonts, &t);
        (self.back, self.settle) = (back, settle);
        if self.line != line {
            self.line = line;
            self.stale = self.stale.around(&Rect::new(0, 0, c.size.w, TOP));
        }
        let working = !state.turns.is_empty() && state.network.is_some();
        self.glow.aim(if working { 256 } else { 0 });
        self.lay_out(state, now, c.size, fonts, &t);
        self.draw_moved(state, c, fonts)
    }

    /// The canvas is a new one, so the next time draw all of it.
    pub fn forget(&mut self) {
        self.stale = self.wall.1 .0;
    }

    /// Draw again what `glide` moved, when nothing else is new.
    pub fn draw_moved(&mut self, state: &State, c: &mut Canvas, fonts: &mut Fonts) -> Rect {
        let t = Theme::named(&state.theme);
        let open = self.agent.is_open();
        if core::mem::replace(&mut self.was_open, open) != open && self.calm && self.stale != c.size {
            let mut there = Ease::rest(0);
            there.aim(256);
            self.fades = Some((c.read(c.size), there));
        }
        if self.fades.is_some() {
            self.stale = c.size;
        }
        let look = [self.glow.get(), self.touch.get().min(256), self.scroll.get() + self.pull.get(), self.arrived.get(), self.covered.get(), self.bar.get(), self.over_was];
        if look[0] != self.look[0] {
            self.stale = self.stale.around(&light(c.size));
        }
        // Until the page has come in, what is on it isn't where it will be.
        if look[1..4] != self.look[1..4] || look[3] < 256 {
            self.stale = self.stale.around(&self.around_content());
        }
        // Where the page fades out moves with the keyboard, and the bar is at the side.
        let foot = |[_, _, _, _, covered, _, over]: [i32; 7]| Rect::new(0, c.size.h - covered - over - FOOT, c.size.w, covered + over + FOOT).intersect(&self.around_content());
        if (look[4], look[6]) != (self.look[4], self.look[6]) {
            self.stale = self.stale.around(&foot(look)).around(&foot(self.look));
        }
        if look[4..6] != self.look[4..6] {
            self.stale = self.stale.around(&Rect::new(c.size.w - BAR_W, TOP, BAR_W, c.size.h - TOP));
        }
        self.look = look;
        let lit = [self.over.glow(OVER), self.pressed.glow(PRESSED)];
        for (old, new) in self.lit.into_iter().zip(lit).filter(|(old, new)| old != new) {
            self.stale = self.stale.around(&self.lights(old)).around(&self.lights(new));
        }
        self.lit = lit;
        let ringed = self.pick.filter(|own| !matches!(own, Own::Agent(_)));
        if core::mem::replace(&mut self.ringed, ringed) != ringed {
            self.stale = self.stale.around(&Rect::new(0, 0, c.size.w, TOP));
        }
        let caret = self.scene.show_caret(self.caret_shown(), &t);
        self.stale = self.stale.around(&self.stains(caret));
        let stale = core::mem::take(&mut self.stale).intersect(&c.size);
        let mut drawn = core::mem::take(&mut self.drawn);
        drawn.resize(self.wall.2.len(), 0);
        let n = c.scale();
        Canvas::sharp(&mut drawn, c.size.w, c.size.h, (c.size.w * n) as usize, n).clipped(stale, |c| self.paint(stale, c, fonts, &t));
        self.drawn = drawn;
        let hint = state.tour.and_then(|t| self.hint(t, state));
        let talk = Talk {
            hint,
            prompt: &self.prompt,
            marked: self.marked.within(&self.prompt),
            notice: self.notice.as_deref(),
            active: self.focus.is_none() && self.pick.is_none() && !self.playing,
            pick: self.pick.and_then(|own| if let Own::Agent(i) = own { Some(i) } else { None }),
            lit: self.lit,
            caret: self.caret_shown(),
            playing: self.playing,
            fading: self.fades.as_ref().is_some_and(|(_, there)| there.get() < 256),
            covered: (self.covered.get(), self.covered.target()),
            page: &self.page,
        };
        let drawn = self.agent.draw(state, &talk, (&self.drawn, stale), c, fonts, &t);
        let now = if self.fades.is_some() { c.read(c.size) } else { Vec::new() };
        match self.fades.take_if(|(old, there)| there.get() == 256 || old.len() != now.len()) {
            Some(_) => {}
            None => if let Some((old, there)) = &self.fades {
                c.fade(c.size, c.size, old, &now, there.get() as u32);
            }
        }
        drawn
    }

    /// What to say to someone who is being shown around, and what they can press.
    fn hint(&self, tour: Tour, state: &State) -> Option<(String, Vec<Offer>)> {
        let open = match &self.page {
            // It's there to be read.
            Page::About => return None,
            Page::View(name) => Some(name.as_str()),
            _ => None,
        };
        // On a low screen, such as a phone's on its side, a page would be hidden behind it.
        if self.page != Page::Home && self.wall.1 .0.h - self.covered.target() < 440 {
            return None;
        }
        if let Some(demo) = self.demo.as_ref().filter(|_| tour == Tour::Ask && !self.welcomed) {
            return Some((demo.hello(), Demo::offers()));
        }
        // Its ideas are on Home.
        if tour == Tour::Ask && self.page != Page::Home && self.prompt.is_empty() {
            return None;
        }
        let (words, ask) = match self.prompt.is_empty() {
            true => tour.says(state, open),
            false => ("Send me this, or change it first.", None),
        };
        let tries = ask.map(|ask| Offer::Try(ask.into()));
        Some((words.into(), tries.into_iter().chain([Offer::EndTour]).collect()))
    }

    /// The content, and the light around its cards.
    fn around_content(&self) -> Rect {
        let size = self.wall.1 .0;
        // The shadows of cards go past its sides, and the bar is at the edge of the screen.
        Rect::new(0, TOP, size.w, size.h - TOP)
    }

    /// Where this part of the page was last drawn, as far as it can be seen.
    fn on_screen(&self, r: Rect) -> Rect {
        Rect { x: r.x + self.content.x, y: r.y + self.content.y - self.look[2], ..r }.intersect(&self.content)
    }

    /// The same, with what may stand out from it.
    fn stains(&self, r: Rect) -> Rect {
        let on = Rect { x: r.x + self.content.x, y: r.y + self.content.y - self.look[2], ..r };
        if r.is_empty() { r } else { on.inset(-RING).intersect(&self.around_content()) }
    }

    /// Work out what the page shows now, and which part of it that changes.
    fn lay_out(&mut self, state: &State, now: u64, full: Rect, fonts: &mut Fonts, t: &Theme) {
        let widest = full.w - 2 * PAD;
        let live = Live(state, now);
        let tree = match &self.page {
            Page::View(name) => match (&self.app, state.views.get(name)) {
                (Some(app), Some(v)) => app.tree(v, &live),
                (None, Some(v)) => v.tree.clone(),
                _ => Node::Column { children: Vec::new() },
            },
            Page::History => {
                if let Some((by, width)) = self.slid.take() {
                    self.history.slide(by, width, state);
                }
                self.history.now = state.events;
                self.history.page(state, widest.min(READING))
            }
            page => built_in_page(page, &live, self.demo.as_ref(), widest.min(PAGE)),
        };
        // The past shows its own files and timers.
        let live = match self.history.state().filter(|_| self.page == Page::History) {
            Some(then) => Live(then, then.now),
            None => live,
        };
        let old = core::mem::replace(&mut self.tree, tree);
        let most = match self.page {
            Page::Home | Page::View(_) => self.tree.page(),
            // Lines of text shouldn't get longer than eyes can follow.
            _ => READING,
        };
        let w = widest.min(most);
        let before = (self.content, self.around_content());
        let top = if self.tree.is_titled() { TOP } else { TOP + BARE };
        self.content = Rect::new((full.w - w) / 2, top, w, full.h - top);
        let mut scene = layout_scrolled(&self.tree, w, fonts, t, &live, &self.fields, self.focus.map(|i| (i, self.field_marked)), &self.scrolled);
        if self.scene_page != self.page {
            self.gone = None;
        } else if let Some(i) = self.focus {
            self.focus = follow(&self.scene, i, &scene);
            if self.focus.is_none() {
                // After the nearest one before it that is still there.
                let before = (0..i).rev().take(8).find_map(|j| follow(&self.scene, j, &scene));
                self.gone = Some(before.map_or(i.saturating_sub(8), |j| j + 1));
            }
            if self.focus != Some(i) {
                scene = layout_scrolled(&self.tree, w, fonts, t, &live, &self.fields, self.focus.map(|i| (i, self.field_marked)), &self.scrolled);
            }
        }
        scene.show_caret(self.caret_shown(), t);
        let old_scene = core::mem::replace(&mut self.scene, scene);
        let changed = self.scene.changed(&old_scene);
        // The bar says how much there is.
        let longer = self.scene.height != old_scene.height && self.bar.get() > 0;
        self.stale = self.stale.around(&if self.content != before.0 || longer {
            before.1.around(&self.around_content())
        } else {
            self.stains(changed)
        });
        if self.scene_page != self.page {
            // Swapped at once, nobody would see what happened.
            self.before.clone_from(&self.drawn);
            self.arrived = Ease::rest(0);
            self.arrived.aim(256);
            self.touched.clear();
        }
        self.notice_changes(&old, state);
        self.scene_page = self.page.clone();
        self.keep_in_reach();
        self.look_under();
    }

    /// Paint the page and what is behind it. Nothing outside `r` changes.
    fn paint(&self, r: Rect, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        c.put(r, c.size, &self.wall.2);
        let [glow, touch, scroll, arrived, covered, bar, over] = self.look;
        if glow > 0 {
            c.glow(light(c.size), t.lamp, t.glow() * glow as u32 / 256);
        }
        // What scrolls out at the top fades into the wallpaper, and so does what goes below the pill.
        let top = Rect { h: scroll.clamp(0, 24), ..Rect::new(0, self.content.y, c.size.w, 0) };
        let foot = c.size.h - covered - over;
        let foot = Rect::new(0, foot - FOOT, c.size.w, FOOT + covered + over).intersect(&r);
        let (above, below) = (c.read(top), c.read(foot));
        let lower = scroll - if self.calm { 0 } else { self.from } * (256 - arrived) / 256;
        let by = (self.content.x, self.content.y - lower);
        c.clipped(self.around_content(), |c| self.scene.lift(c, by, t));
        self.scene.draw(c, fonts, self.content, lower);
        c.clipped(self.around_content(), |c| self.scene.draw_ring(c, by, t));
        c.clipped(self.content, |c| {
            for Glow { rect, radius, much, .. } in self.lit.iter().filter(|l| l.on == On::Page && l.much > 0) {
                let at = Rect { x: rect.x + self.content.x, y: rect.y + self.content.y - lower, ..*rect };
                c.rounded(at, *radius, t.text | (255 - *much as u32) << 24);
            }
        });
        if touch > 0 {
            c.clipped(self.around_content(), |c| {
                self.scene.light_cards(c, by, &self.touched, touch as u32, t);
            });
        }
        // Gone before the pill begins, or before the bubble above it.
        let end = c.size.h - covered - over.max(PILL_MIDDLE - agent::BOTTOM) - PILL_MIDDLE;
        c.melt(top, &above, (top.y + 24, top.y));
        c.melt(foot, &below, (end - 40, end));
        if bar > 0 {
            self.draw_bar(c, scroll, covered, bar, t);
        }
        // The old page is gone halfway, or two could be read at once.
        if arrived < 256 && self.before.len() == self.wall.2.len() {
            let page = c.read(c.size);
            c.clipped(Rect { y: TOP, h: c.size.h - TOP, ..c.size }, |c| c.fade(r, c.size, &self.before, &page, (2 * arrived).min(256) as u32));
        }
        for l in self.lit.iter().filter(|l| l.on == On::Line && l.much > 0) {
            c.rounded(l.rect, l.radius, t.text | (255 - l.much as u32) << 24);
        }
        let ring = match self.ringed {
            Some(Own::Back) => self.back_shape(),
            Some(Own::Settle) => self.settle_shape(),
            _ => Rect::default(),
        };
        if !ring.is_empty() {
            c.ring(ring, 16, 2, t.accent);
        }
        if self.back.w > 0 {
            c.icon(fonts, "chevron-left", Rect::new(PAD - 6, 15, 18, 18), t.text);
        }
        for (x, style, color, text) in &self.line {
            c.text(fonts, *style, *x, if *style == Style::BODY { 13 } else { 16 }, *color, text);
        }
    }

    /// A bar at the side that says how far the page is scrolled.
    fn draw_bar(&self, c: &mut Canvas, scroll: i32, covered: i32, shown: i32, t: &Theme) {
        let (seen, all) = (c.size.h - TOP - covered - 12, self.scene.height + FOOT);
        let room = self.content.h - covered;
        if all <= room || seen < 80 {
            return;
        }
        let long = (seen as i64 * room as i64 / all as i64).max(36) as i32;
        let at = (scroll as i64 * (seen - long) as i64 / (all - room) as i64).clamp(0, (seen - long) as i64) as i32;
        c.rounded(Rect::new(c.size.w - BAR_W + 2, TOP + 6 + at, 4, long), 2, t.muted | (255 - (shown * 140 / 256) as u32) << 24);
    }

    /// See which cards an agent has just changed.
    fn notice_changes(&mut self, old: &Node, state: &State) {
        let seen = core::mem::replace(&mut self.noticed, state.events);
        let Page::View(name) = &self.page else { return };
        let Some(view) = state.views.get(name) else { return };
        if view.touched <= seen {
            return;
        }
        let mut before = Vec::new();
        old.walk(&mut |n| before.extend(n.is_card().then_some(n)));
        let mut after = Vec::new();
        self.tree.walk(&mut |n| after.extend(n.is_card().then_some(n)));
        let mut around = Rect::default();
        self.touched.clear();
        for (i, (node, r)) in after.iter().zip(self.scene.cards()).enumerate() {
            // Inside a card that already glows, nothing else needs to.
            if !before.contains(node) && !around.contains(r.x, r.y) {
                self.touched.push(i);
                around = r;
            }
        }
        if !self.touched.is_empty() {
            // Starting above the brightest holds it there for a moment.
            self.touch = Ease::rest(1024);
            self.touch.aim(0);
            self.stale = self.stale.around(&self.around_content());
        }
    }
}

fn opened_at(state: &State, screen: u64) -> u64 {
    state.screens.get(&screen).map_or(0, |s| s.opened_at)
}

/// The same place, made large enough for a finger.
fn large(r: Rect) -> Rect {
    let more = |size: i32| ((TOUCH - size) / 2).clamp(0, 8);
    let (x, y) = (more(r.w), more(r.h));
    Rect::new(r.x - x, r.y - y, r.w + 2 * x, r.h + 2 * y)
}

/// Which thing to press in the `new` scene is the one that was at `i`, so that the focus stays on it
/// when others come or go. Nothing, if it's gone: the next Enter would press something else.
fn follow(old: &Scene, i: usize, new: &Scene) -> Option<usize> {
    let was = old.hits.get(i)?;
    // An app only numbers what can be pressed, so there it's known by what it says, and by what stands next to it.
    let says = |s: &Scene, h: &Hit| -> String {
        let (top, foot) = (h.rect.y, h.rect.y + h.rect.h);
        let beside = |r: &Rect| r.y + r.h / 2 >= top && r.y + r.h / 2 < foot;
        s.words().into_iter().filter(|(r, _, _)| beside(r)).map(|(_, _, text)| text + " ").collect::<String>() + s.sign(h.rect).unwrap_or("")
    };
    let said = says(old, was);
    let same = |s: &Scene, h: &Hit| match (&h.target, &was.target) {
        (Target::Input { name, .. }, Target::Input { name: other, .. }) => name == other,
        (Target::Button { action, .. }, Target::Button { action: other, .. }) | (Target::Canvas { action, .. }, Target::Canvas { action: other, .. }) => {
            if action["do"] == fos_app::CALL { other["do"] == fos_app::CALL && says(s, h) == said } else { action == other }
        }
        _ => false,
    };
    let stayed = |h: &Hit| old.hits.len() == new.hits.len() && (h.rect.x, h.rect.y) == (was.rect.x, was.rect.y) && core::mem::discriminant(&h.target) == core::mem::discriminant(&was.target);
    let there = new.hits.get(i).filter(|h| stayed(h));
    if there.is_some_and(|h| same(new, h)) {
        return Some(i);
    }
    let nth = old.hits[..i].iter().filter(|h| same(old, h)).count();
    let found = new.hits.iter().enumerate().filter(|(_, h)| same(new, h)).nth(nth).map(|(i, _)| i);
    // One that stayed where it is can do or say something else now, such as a switch.
    found.or(there.map(|_| i))
}

/// Where the agent's light falls into the room while it works.
fn light(full: Rect) -> Rect {
    let h = full.h * 9 / 10;
    // On a phone it's wider than the screen, or it would be a column.
    let w = (full.w * 9 / 10).max(h);
    Rect::new((full.w - w) / 2, full.h - h / 2, w, h)
}

/// Where a piece of text starts, how it looks, and what it says.
type Word = (i32, Style, u32, String);

/// One quiet line at the top: the way back, and what the machine itself is doing. Also
/// returns where to press for the way back, and to settle what needs an answer.
fn status_line(state: &State, now: u64, status: Status, above: Option<&str>, w: i32, fonts: &mut Fonts, t: &Theme) -> (Vec<Word>, Rect, Rect) {
    let date = date(now);
    let (day, clock) = date.split_once(", ").unwrap_or(("", &date));
    let mut line = Vec::new();
    let mut x = PAD;
    // Where it is, if there is room for it. A phone has none for all of them, and the first ones matter most.
    let mut item = |x: &mut i32, style: Style, color: u32, text: &str| {
        let at = Rect::new(*x, 0, fonts.width(style, text), TOP);
        *x += at.w + 24;
        let fits = at.x + at.w <= w - PAD;
        if fits {
            line.push((at.x, style, color, text.into()));
        }
        fits.then_some(at)
    };
    let mut back = Rect::default();
    if let Some(name) = above {
        x += 12;
        // The arrow stands before it.
        back = item(&mut x, Style::BODY, t.text, name).map_or(back, |r| Rect::new(0, 0, (r.x + r.w + 16).max(2 * TOUCH), TOP));
    }
    match &state.network {
        Some(_) if above.is_none() => {
            item(&mut x, Style::CAPTION, t.muted, day);
        }
        Some(_) => {}
        None => {
            item(&mut x, Style::CAPTION, t.warn, "No network");
        }
    }
    if !status.durable {
        item(&mut x, Style::CAPTION, t.bad, "Nothing is being saved");
    }
    let held = |e: &&Effect| matches!(e.state, EffectState::Waiting { .. }) && e.kind.needs_network();
    let held = state.effects.values().filter(held).count();
    if held > 0 && state.network.is_none() {
        item(&mut x, Style::CAPTION, t.warn, &format!("{held} waiting for the network"));
    }
    let mut settle = None;
    match state.effects.values().filter(|e| e.state == EffectState::Unknown).count() {
        0 => {}
        1 => settle = item(&mut x, Style::CAPTION, t.warn, "1 thing needs an answer"),
        n => settle = item(&mut x, Style::CAPTION, t.warn, &format!("{n} things need an answer")),
    }
    // The time matters least.
    let at = w - PAD - fonts.width(Style::CAPTION, clock);
    if x <= at {
        line.push((at, Style::CAPTION, t.text, clock.into()));
    }
    (line, back, settle.unwrap_or_default())
}
