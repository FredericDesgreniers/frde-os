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
mod thing;
mod travel;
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
use fos_harness::{date, Command, Effect, EffectState, Live, Past, State, Tour, Web, When, THE_SYSTEM};
use fos_ui::{fill_action, At, layout, layout_scrolled, to_end, wallpaper, TURNS, Canvas, Fonts, Hit, InputLine, Node, Rect, Said, Scene, Selection, Style, Target, Theme, REACH};
use hand::{Glow, Hand, How, Lit, On};
use history::{History, Look};
use pages::built_in_page;
use thing::Things;
use travel::{Here, Travel};
pub use words::{Read, Role};
use fos_json::Value;

/// Height of the status line.
const TOP: i32 = 48;
/// The room above a page without a title.
const BARE: i32 = 12;
/// In how much a page fades out above its foot.
const MELTS: i32 = 20;
/// How far the ring around what has the focus stands out.
const RING: i32 = 5;
/// How large the button is that leads to the end of a conversation, and from how far away it shows.
const END_W: i32 = 36;
const END_FAR: i32 = 160;
const PAD: i32 = 24;
/// How a wheel or a key moves a page: gently off, and the next turn joins in without a jolt.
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
/// Between two pushes of a hand, a page isn't still yet.
const STILL_MS: u64 = 100;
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
/// How the sun turns into the moon.
const NIGHT_MS: i64 = 110;
/// How strong those lights are, of 256.
const OVER: i32 = 13;
const PRESSED: i32 = 34;
/// Two clicks within this time select a word.
const DOUBLE_MS: u64 = 400;
/// How long something that turns takes to go around.
const TURN_MS: u64 = 1200;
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

/// The account that it can ask for.
pub const GOOGLE: &str = "google";
/// How it asks for that.
const ASKS: &str = "For this I need your Google account, to read your calendar and mail for an hour. Shall we connect it?";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status<'a> {
    /// False when running from memory because there's no usable disk.
    pub durable: bool,
    /// What the agent is saying, while its answer is still coming.
    pub saying: Option<&'a str>,
    /// Something waits until the person connects their Google account, or says no.
    pub asks: bool,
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

/// Where the parts of a page are on the screen.
#[derive(Clone, Copy, Default, PartialEq)]
struct Seat {
    /// Where the page has its top left corner.
    by: (i32, i32),
    /// Where on the page its foot begins, which stays in sight, and where its top left
    /// corner would be if all of it was drawn as far down as that.
    foot: Option<(i32, i32)>,
    /// Where its side ends, across, which stays where it is, and how far down the screen that begins.
    side: Option<(i32, i32)>,
}

impl Seat {
    /// Where the foot begins on the screen.
    fn top(&self) -> Option<i32> {
        self.foot.map(|(f, by)| f + by)
    }

    /// What the page ends above: its foot, with this much more that is gone because the agent says something there.
    fn end(&self, over: i32) -> Option<i32> {
        self.top().map(|y| y - over)
    }

    fn is_foot(&self, r: Rect) -> bool {
        !self.is_side(r) && self.foot.is_some_and(|(f, _)| r.y >= f)
    }

    fn is_side(&self, r: Rect) -> bool {
        self.side.is_some_and(|(to, _)| r.x < to)
    }

    fn place(&self, r: Rect) -> Rect {
        let y = match (self.side, self.foot) {
            (Some((_, y)), _) if self.is_side(r) => y,
            (_, Some((_, y))) if self.is_foot(r) => y,
            _ => self.by.1,
        };
        Rect { x: r.x + self.by.0, y: r.y + y, ..r }
    }

    /// The other way around.
    fn on_page(&self, x: i32, y: i32) -> (i32, i32) {
        if let Some((_, top)) = self.side.filter(|(to, _)| x - self.by.0 < *to) {
            return (x - self.by.0, y - top);
        }
        let on = match self.foot {
            Some((f, by)) if y - by >= f => y - by,
            // Between the end of a short page and its foot, there is nothing.
            Some((f, _)) if y - self.by.1 >= f => i32::MIN / 2,
            _ => y - self.by.1,
        };
        (x - self.by.0, on)
    }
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

/// Where the keys go. Only one of these can be, and nothing falls back to the prompt by itself, or
/// an Enter for something else would send what is still being written there.
#[derive(Clone, Debug, Default, PartialEq)]
enum Keys {
    #[default]
    Prompt,
    /// To the app on the page.
    App,
    /// To this one of the page's hits.
    Page(usize),
    Own(Own),
    /// To something that is gone, so nowhere. The next Tab goes on from where that was.
    Gone(usize),
}
impl Keys {
    fn page(&self) -> Option<usize> {
        if let Keys::Page(i) = self { Some(*i) } else { None }
    }
}

/// What has the focus and isn't on the page.
#[derive(Clone, Debug, PartialEq)]
enum Own {
    /// The way back.
    Back,
    /// From the light theme to the dark one, and back.
    Theme,
    /// What needs an answer.
    Settle,
    /// The end of a conversation, for whoever reads further up.
    End,
    /// One of the agent's own buttons.
    Agent(Touch),
}

pub struct Shell {
    /// Which of the machine's screens this is.
    screen: u64,
    prompt: String,
    /// What is selected in the prompt.
    marked: Selection,
    page: Page,
    keys: Keys,
    /// How often whoever hears the screen said where they are.
    stood: usize,
    /// The page that a press leads to, once the system has it open.
    led: Option<Page>,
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
    /// Where this page was scrolled to before it became one that is read from its end.
    listed: i32,
    /// Where someone was in such a page when it gave way to another one, if that wasn't its end.
    read_at: Option<(String, i32)>,
    /// What was pressed on it last, until that changed something.
    tapped_at: Option<Rect>,
    /// Someone pressed something and did nothing since. An input that asks for it gets the focus when it
    /// comes because of that, and never while someone is typing somewhere else.
    came: bool,
    /// How well the bar shows that says how far the page is scrolled, and since when it stood still.
    bar: Ease,
    still_ms: u64,
    /// The hand holds the knob of History's timeline, and was here.
    sliding: Option<i32>,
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
    /// The sun or moon beside it, how far it is from the first to the second, up to 256, and how it was drawn.
    sky: Rect,
    night: Ease,
    night_was: i32,
    /// Where something needs an answer.
    settle: Rect,
    /// Where to press to get to the end of a conversation.
    to_end: Rect,
    end_button: Scene,
    /// How far each box on the page that scrolls is, by its place in `Scene::scrolls`.
    scrolled: BTreeMap<usize, (Ease, Ease)>,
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
    /// The same of what stays there, because a picture must not change what the next one looks like.
    kept_was: i32,
    hand: Hand,
    /// How far a phone's keyboard lifts what is at the bottom, on its way as the keyboard is.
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
    /// Where the parts of the page are in `drawn`.
    seated: Seat,
    /// How far what turns is, for how long it does, and where that has to be drawn again.
    turn: i32,
    turned_ms: u64,
    spots: Vec<Rect>,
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
    history: History,
    demo: Option<Demo>,
    /// Whether someone new has seen that it's a demo.
    welcomed: bool,
    /// The step of the tour that shows, and the one that someone swiped away. The next one shows again.
    hinted: Option<Tour>,
    waved: Option<Tour>,
    /// Whether it asks for an account, as in `Status`.
    asks: bool,
    /// Someone swiped that away, which the system doesn't know yet.
    skips: bool,
    outside: Option<Outside>,
    /// What hands do to the maps on the page.
    travel: Travel,
    /// The time that the page was drawn for.
    seen_now: u64,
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
            keys: Keys::Prompt,
            led: None,
            stood: 0,
            fields: BTreeMap::new(),
            field_marked: Selection::default(),
            clip: None,
            clicked: None,
            clicked_ms: 0,
            caret_ms: 0,
            scroll: Ease::default(),
            listed: 0,
            read_at: None,
            tapped_at: None,
            came: false,
            pull: Ease::default(),
            left_at: Vec::new(),
            bar: Ease::default(),
            still_ms: 0,
            sliding: None,
            calm: false,
            fades: None,
            was_open: false,
            before: Vec::new(),
            from: ARRIVE,
            back: Rect::default(),
            sky: Rect::default(),
            night: Ease::default(),
            night_was: 0,
            settle: Rect::default(),
            to_end: Rect::default(),
            end_button: Scene::default(),
            scrolled: BTreeMap::new(),
            held: None,
            pointer: None,
            over: Lit::default(),
            pressed: Lit::default(),
            over_was: 0,
            kept_was: 0,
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
            seated: Seat::default(),
            turn: 0,
            turned_ms: 0,
            spots: Vec::new(),
            lit: Default::default(),
            ringed: None,
            stale: Rect::default(),
            line: Vec::new(),
            scene: Scene::default(),
            scene_page: page,
            content: Rect::default(),
            app: None,
            history: History::default(),
            tree: Node::Divider,
            demo: None,
            welcomed: true,
            hinted: None,
            waved: None,
            asks: false,
            skips: false,
            outside: None,
            travel: Travel::default(),
            seen_now: 0,
        }
    }

    /// This machine is a demo, and says so.
    pub fn demo(self, demo: Demo) -> Self {
        Shell { demo: Some(demo), welcomed: false, ..self }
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

    /// Take back what `notify` said.
    pub fn quiet(&mut self) {
        self.notice = None;
    }

    /// Whether things should get where they go at once, for people who get sick from motion.
    pub fn calm(&mut self, calm: bool) {
        self.calm = calm;
    }

    /// Take the place of this one, for the same listener.
    pub fn instead_of(mut self, old: &Shell) -> Self {
        self.stood = old.stood;
        self
    }

    /// Go on as this screen, on a machine that may not have heard what we last told it.
    pub fn move_to(&mut self, screen: u64) {
        (self.screen, self.left, self.toured) = (screen, None, false);
    }

    /// What pressing Enter would do, if a button has the focus.
    pub fn focused(&self) -> Option<&Value> {
        match &self.scene.hits.get(self.keys.page()?)?.target {
            Target::Button { action, .. } | Target::Canvas { action, .. } | Target::Map { action, .. } => Some(action),
            Target::Input { .. } | Target::Zoom { .. } => None,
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
            self.leaves_maps();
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
            (self.listed, self.read_at, self.tapped_at) = (0, None, None);
        }
        self.welcomed |= page == Page::About;
        self.page = page;
        // What had the keys went with its page. A second Enter for that isn't for a draft.
        self.keys = if self.prompt.is_empty() || self.keys == Keys::Prompt { Keys::Prompt } else { Keys::Gone(0) };
        self.let_go();
        (self.pull, self.bar) = Default::default();
        self.scrolled.clear();
        self.lets_go_of_page();
        self.held = None;
        (self.over, self.pressed) = Default::default();
    }

    /// Go to a page that the system has open now. Unless someone just asked for it, what they were
    /// on is gone.
    fn led_to(&mut self, page: Page) {
        let asked = self.led.take().is_some_and(|led| led == page) || self.keys == Keys::Prompt;
        self.show(page);
        if !asked {
            self.keys = Keys::Gone(0);
        }
    }

    /// Follow changes in state, such as an agent opening a view.
    fn sync(&mut self, state: &State) {
        self.agent.listen(state);
        if opened_at(state, self.screen) != self.seen_open {
            self.seen_open = opened_at(state, self.screen);
            match state.open_on(self.screen) {
                Some(v) => self.led_to(Page::View(v.into())),
                None if matches!(self.page, Page::View(_)) => self.led_to(Page::Home),
                None => {}
            }
        }
        if matches!(&self.page, Page::View(v) if !state.views.contains_key(v)) {
            self.led_to(Page::Home);
        }
        let view = match &self.page {
            Page::View(name) => state.views.get(name).filter(|v| v.is_app()).map(|v| (name, v)),
            _ => None,
        };
        let Some((name, view)) = view else {
            self.app = None;
            self.stop_playing();
            return;
        };
        if !self.app.as_ref().is_some_and(|a| a.is(name, view)) {
            let app = Shown::new(name, view, state);
            if self.prompt.is_empty() && app.wants_keys() && self.keys == Keys::Prompt {
                self.keys = Keys::App;
            }
            self.app = Some(app);
        }
        if let Some(app) = &mut self.app {
            app.sync(view, state);
            if !app.wants_keys() {
                self.stop_playing();
            }
        }
    }

    /// The app takes no keys any more, and what was meant for it isn't for the prompt.
    fn stop_playing(&mut self) {
        if self.keys == Keys::App {
            self.keys = Keys::Gone(0);
        }
    }

    /// Whether this can still be pressed.
    fn has(&self, own: &Own) -> bool {
        match own {
            Own::Back => self.back.w > 0 && !self.agent.is_open(),
            Own::Theme => self.sky.w > 0 && !self.agent.is_open(),
            Own::Settle => self.settle.w > 0 && !self.agent.is_open(),
            Own::End => self.to_end.w > 0 && !self.agent.is_open(),
            Own::Agent(touch) => self.agent.button(touch).is_some(),
        }
    }

    /// Something that nobody can find any more had the focus, or was meant to get it.
    fn lose(&mut self) {
        self.keys = Keys::Gone(match self.keys {
            Keys::Page(i) | Keys::Gone(i) => i,
            Keys::Own(_) => self.scene.hits.len(),
            Keys::Prompt | Keys::App => 0,
        });
    }

    /// Go to a page because the user asked. Which view is open is part of the
    /// system's state, so that takes a command.
    fn go(&mut self, page: Page) -> Option<Intent> {
        self.agent.set_open(false);
        if let Page::View(name) = page {
            self.led = Some(Page::View(name.clone()));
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

    /// Tell the system when the view it thinks is open has left the screen, when the conversation
    /// has come up that the tour ends with, or when a question was swiped away.
    pub fn left(&mut self, state: &State) -> Option<Command> {
        self.sync(state);
        self.toured &= state.tour == Some(Tour::Look);
        if state.tour == Some(Tour::Look) && self.agent.is_open() && !self.toured {
            self.toured = true;
            return Some(Command::Tour { on: false });
        }
        if core::mem::take(&mut self.skips) && self.asks {
            return Some(Command::AccountSkip { account: GOOGLE.into() });
        }
        if let Some(command) = self.rested(state) {
            return Some(command);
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
        let playing = self.keys == Keys::App;
        let free = !self.agent.is_open() && (playing || self.prompt.is_empty() && matches!(self.keys, Keys::Prompt | Keys::Gone(_)));
        let app = self.app.as_ref().filter(|a| a.wants_keys() && free)?;
        let mut letter = [0; 4];
        let key = match key {
            Key::Up => "ArrowUp",
            Key::Down => "ArrowDown",
            Key::Left | Key::Edit(Edit::Select(To::Left)) => "ArrowLeft",
            Key::Right | Key::Edit(Edit::Select(To::Right)) => "ArrowRight",
            Key::Char(c) if playing => c.encode_utf8(&mut letter),
            Key::Enter if playing => "Enter",
            Key::Backspace if playing => "Backspace",
            _ => return None,
        };
        Some(Intent::User(Command::AppKey { name: app.name.clone(), key: key.to_string() }))
    }

    pub fn key(&mut self, key: Key, state: &State) -> Option<Intent> {
        self.sync(state);
        (self.caret_ms, self.came) = (0, false);
        // A button that is gone has no focus, but what was meant to press it isn't for the prompt.
        self.led = None;
        if matches!(&self.keys, Keys::Own(own) if !self.has(own)) {
            self.lose();
        }
        if matches!(self.keys, Keys::Gone(_)) {
            match key {
                Key::Enter | Key::Char(' ') | Key::Edit(Edit::Insert('\n')) => return None,
                Key::Char(_) | Key::Backspace | Key::Edit(_) | Key::Esc | Key::Agent => self.keys = Keys::Prompt,
                _ => {}
            }
        }
        if let Some(i) = self.play(key) {
            return Some(i);
        }
        if !self.agent.is_open() && self.steers_map(key) {
            return None;
        }
        match key {
            Key::Agent if self.keys == Keys::Prompt => self.agent.set_open(!self.agent.is_open()),
            Key::Agent => self.keys = Keys::Prompt,
            Key::Esc if self.agent.is_open() => {
                self.keys = Keys::Prompt;
                self.agent.set_open(false);
            }
            Key::Esc => {
                // What is typed in an input goes with its page, so the first one only leaves the input.
                let typing = self.keys.page().is_some() && !self.on_button();
                self.keys = Keys::Prompt;
                let told = self.agent.hush() | self.notice.take().is_some();
                if !typing && !told && self.page != Page::Home {
                    return self.go(Page::Home);
                }
            }
            Key::Tab | Key::BackTab => {
                // First the page, then what is at the top, then the agent's buttons, and then the prompt again.
                let open = self.agent.is_open();
                let mut stops: Vec<Keys> = (0..if open { 0 } else { self.scene.hits.len() }).map(Keys::Page).collect();
                stops.extend([Own::End, Own::Back, Own::Theme, Own::Settle].into_iter().filter(|own| self.has(own)).map(Keys::Own));
                stops.extend(self.agent.buttons().into_iter().map(|(_, touch)| Keys::Own(Own::Agent(touch))));
                let gone = if let Keys::Gone(i) = self.keys { (!open).then_some(i) } else { None };
                let next = match (stops.iter().position(|s| *s == self.keys), key == Key::Tab) {
                    (None, true) if gone.is_some() => gone.and_then(|i| stops.get(i)),
                    (None, false) if gone.is_some() => gone.and_then(|i| i.checked_sub(1)).and_then(|i| stops.get(i)),
                    (None, true) => stops.first(),
                    (None, false) => stops.last(),
                    (Some(i), true) => stops.get(i + 1),
                    (Some(i), false) => i.checked_sub(1).and_then(|i| stops.get(i)),
                };
                self.keys = next.cloned().unwrap_or_default();
                // Typing replaces what was in it.
                self.field_marked = Selection::ALL;
                self.reveal_focus();
            }
            Key::Up if self.move_line(-1) => {}
            Key::Down if self.move_line(1) => {}
            Key::Up => self.scroll_by(-60, How::Glide),
            Key::Down => self.scroll_by(60, How::Glide),
            Key::PageUp => self.scroll_by(-self.one_page(), How::Glide),
            Key::PageDown => self.scroll_by(self.one_page(), How::Glide),
            Key::Edit(Edit::Move(To::Start)) if self.nothing_to_edit() => self.scroll_by(i32::MIN / 2, How::Glide),
            Key::Edit(Edit::Move(To::End)) if self.nothing_to_edit() => self.scroll_by(i32::MAX / 2, How::Glide),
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
            // Shift+Enter, or a line that ends in what is pasted. Neither sends anything.
            Key::Edit(Edit::Insert('\n')) if self.on_button() => return self.enter(state),
            Key::Edit(Edit::Insert('\n')) if self.long_input().is_none() => self.edit(Edit::Insert(' ')),
            Key::Edit(edit) => self.edit(edit),
            Key::Enter if self.long_input().is_some_and(|(_, send)| !send) => self.edit(Edit::Insert('\n')),
            Key::Enter => return self.enter(state),
        }
        None
    }

    /// The lines on screen of the input that has the focus, if there can be more than one, and
    /// whether Enter is for when it's done.
    fn long_input(&self) -> Option<(&[InputLine], bool)> {
        match &self.scene.hits.get(self.keys.page()?)?.target {
            Target::Input { name, lines, .. } => {
                let mut long = None;
                self.tree.walk(&mut |n| match n {
                    Node::Input { name: other, lines, send, .. } if other == name && *lines > 1 => long = Some(*send),
                    _ => {}
                });
                long.map(|send| (&lines[..], send))
            }
            _ => None,
        }
    }

    /// Move the caret a line up or down, in an input that has more than one.
    fn move_line(&mut self, by: i32) -> bool {
        let Some((lines, _)) = self.long_input() else { return false };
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
        let typing = match self.keys.page().and_then(|i| self.scene.hits.get(i)) {
            Some(hit) => matches!(hit.target, Target::Input { .. }),
            None => !self.prompt.is_empty(),
        };
        self.page == Page::History && !self.agent.is_open() && !typing
    }

    /// As much as can be seen at once, less a little to go on from.
    fn one_page(&self) -> i32 {
        (self.content.h - self.covered.target() - FOOT - self.foot_height() - 40).max(100)
    }

    /// There is no text for a caret to go to the start or the end of.
    fn nothing_to_edit(&self) -> bool {
        self.on_button() || self.keys.page().is_none() && self.prompt.is_empty()
    }

    fn on_button(&self) -> bool {
        matches!(self.keys, Keys::Own(_)) || self.keys.page().and_then(|i| self.scene.hits.get(i)).is_some_and(|h| !matches!(h.target, Target::Input { .. }))
    }

    fn edit(&mut self, edit: Edit) {
        // A button has no use for letters, so they are for the agent.
        if matches!(self.keys, Keys::Own(_)) || matches!(edit, Edit::Insert(_)) && self.on_button() {
            self.keys = Keys::Prompt;
        }
        let Some(i) = self.keys.page() else {
            return edit::apply(edit, &mut self.prompt, &mut self.marked, &mut self.clip, edit::LINE);
        };
        let most = if self.long_input().is_some() { edit::LINES } else { edit::LINE };
        if let Some(Target::Input { name, value, .. }) = self.scene.hits.get(i).map(|h| &h.target) {
            let old = self.fields.get(name).unwrap_or(value);
            let mut text = old.clone();
            edit::apply(edit, &mut text, &mut self.field_marked, &mut self.clip, most);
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
        // It keeps the focus, so that a second Enter is for the same one too, or for nothing.
        let i = match &self.keys {
            Keys::Prompt => return self.send(state),
            Keys::App | Keys::Gone(_) => return None,
            Keys::Own(own) => return self.press_own(own.clone(), state),
            Keys::Page(i) => *i,
        };
        if !matches!(self.scene.hits.get(i).map(|h| &h.target), Some(Target::Input { .. })) {
            return self.press(i, None, state);
        }
        // Done with this one: on to the next, or to the button that all of it is for.
        let next = self.after(i)?;
        if matches!(self.scene.hits[next].target, Target::Input { .. }) {
            (self.keys, self.field_marked) = (Keys::Page(next), Selection::ALL);
            self.reveal_focus();
            return None;
        }
        self.press(next, None, state)
    }

    fn press_own(&mut self, own: Own, state: &State) -> Option<Intent> {
        match own {
            Own::Back => self.above().and_then(|(page, _)| self.go(page)),
            Own::Theme => Some(Intent::User(Command::ThemeSet { name: if night(state) > 0 { "light" } else { "dark" }.into() })),
            Own::Settle => self.go(Page::Home),
            Own::End => {
                self.scroll.aim(self.ends_page());
                None
            }
            Own::Agent(touch) => self.agent.button(&touch).and_then(|(_, touch)| self.touch(touch, state)),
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
        (self.keys, self.notice, self.caret_ms) = (Keys::Prompt, None, 0);
    }

    /// Show someone around, starting at Home.
    fn tour(&mut self) -> Option<Intent> {
        self.agent.set_open(false);
        self.show(Page::Home);
        self.waved = None;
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
            "budget" => rest.trim_start_matches('$').parse().ok().map(|dollars| Command::BudgetSet { dollars }),
            "theme" if !rest.is_empty() => Some(Command::ThemeSet { name: rest.into() }),
            "reboot" => Some(Command::Power { reboot: true }),
            "off" => Some(Command::Power { reboot: false }),
            "update" => Some(Command::Update),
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
        if matches!(hit.target, Target::Button { .. } | Target::Zoom { .. }) {
            self.pressed = Lit { on: On::Page, rect: hit.rect, radius: hit.radius, much: Ease::rest(256) };
            self.pressed.much.aim(0);
            self.came = true;
            let seat = self.seat(0, self.covered.target());
            let on_foot = seat.is_foot(hit.rect);
            // The foot and the side are always in sight, so only on the page itself can it run away.
            self.tapped_at = (!on_foot && !seat.is_side(hit.rect)).then_some(hit.rect);
            // What someone just sent is at the end, wherever they were reading.
            if on_foot && matches!(hit.target, Target::Button { main: true, .. }) {
                self.scroll.aim(self.ends_page());
            }
        }
        let place = match &hit.target {
            Target::Canvas { scale, .. } => {
                let (x, y) = at.unwrap_or((hit.rect.w / 2, hit.rect.h / 2));
                Some(At::Canvas(x * scale[0].0 / scale[0].1, y * scale[1].0 / scale[1].1))
            }
            Target::Map { view, corner, .. } => {
                let (x, y) = at.map_or((view.w / 2, view.h / 2), |(x, y)| (x + corner.0, y + corner.1));
                let (lat, lon) = view.place(x as f64, y as f64);
                Some(At::Map(lat, lon))
            }
            _ => None,
        };
        match &hit.target {
            Target::Input { .. } => {
                self.keys = Keys::Page(i);
                None
            }
            Target::Zoom { map, by } => {
                let (map, by) = (map.clone(), *by);
                self.zoom_step(&map, by);
                None
            }
            // There is nothing to press. It can only be moved.
            Target::Map { action, .. } if action.is_null() => None,
            Target::Button { action, .. } | Target::Canvas { action, .. } | Target::Map { action, .. } => {
                self.led = match action["do"].as_str() {
                    Some("view.open") => action["name"].as_str().map(|n| Page::View(n.into())),
                    Some("view.close") => Some(Page::Home),
                    _ => None,
                };
                if state.tour.is_some() {
                    self.agent.read();
                }
                if let (Some(app), Page::View(name)) = (&self.app, &self.scene_page) {
                    if let Some(c) = app.press(&self.tree, action, &self.fields, place).filter(|_| app.name == *name) {
                        if app.wants_keys() {
                            self.keys = Keys::App;
                        }
                        self.fields.clear();
                        return Some(Intent::User(c));
                    }
                }
                if self.scene_page == Page::History {
                    let field = |name: &str| self.fields.get(name).cloned().unwrap_or_default();
                    if self.history.action(action, field) {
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
                    Page::About => {
                        self.outside = Outside::from(action);
                        return None;
                    }
                    _ => {}
                }
                if let Some(At::Map(lat, lon)) = place {
                    self.fields.insert("lat".into(), lat.to_string());
                    self.fields.insert("lon".into(), lon.to_string());
                }
                let action = fill_action(action, &self.fields)?;
                self.fields.clear();
                match &self.scene_page {
                    Page::View(name) => Some(Intent::View { name: name.clone(), action }),
                    _ => fos_json::from_value(action).ok().map(Intent::User),
                }
            }
        }
    }

    /// Something was pressed and let go here.
    pub fn click(&mut self, x: i32, y: i32, state: &State) -> Option<Intent> {
        let intent = self.land(x, y, state);
        self.let_go();
        intent
    }

    /// A press begins here that doesn't wait for its end.
    pub(crate) fn land(&mut self, x: i32, y: i32, state: &State) -> Option<Intent> {
        self.sync(state);
        (self.caret_ms, self.led, self.came) = (0, None, false);
        let before = self.clicked.take();
        // A finger that came down on something else than what is here now meant that.
        if core::mem::take(&mut self.hand.caught) || !self.tapped(x, y) {
            return None;
        }
        self.held = None;
        self.let_go();
        if matches!(self.keys, Keys::Own(_) | Keys::Gone(_)) {
            self.keys = Keys::Prompt;
        }
        match self.agent.click(x, y) {
            Touch::Elsewhere if self.agent.is_open() => {
                self.agent.set_open(false);
                return None;
            }
            Touch::Elsewhere => {}
            Touch::Prompt => {
                self.keys = Keys::Prompt;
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
        if self.sky.contains(x, y) {
            return self.press_own(Own::Theme, state);
        }
        if let Some((page, _)) = self.above().filter(|_| self.back.contains(x, y)) {
            return self.go(page);
        }
        if self.to_end.contains(x, y) {
            return self.press_own(Own::End, state);
        }
        if self.content.contains(x, y) {
            let (px, py) = self.on_page(x, y);
            self.held = self.scrolls_at(x, y).last().map(|n| (n, (x, y)));
            // What is drawn last is on top.
            let Some(i) = self.hit_at(px, py) else {
                if self.app.as_ref().is_some_and(|a| a.wants_keys()) {
                    self.keys = Keys::App;
                }
                return None;
            };
            let r = self.scene.hits[i].rect;
            self.grab(x, y);
            let intent = self.press(i, Some((px - r.x, py - r.y)), state);
            if matches!(self.scene.hits.get(i).map(|h| &h.target), Some(Target::Map { .. })) {
                self.twice(before, i, (px - r.x, py - r.y));
                return intent;
            }
            if matches!(self.scene.hits[i].target, Target::Input { .. }) {
                self.point(x, y);
                self.double(before);
            }
            return intent;
        }
        self.keys = Keys::Prompt;
        None
    }

    /// Where this place on the screen is on the page.
    fn on_page(&self, x: i32, y: i32) -> (i32, i32) {
        self.seat(self.scroll.get() + self.pull.get(), self.covered.get()).on_page(x, y)
    }

    /// Where the parts of the page are on the screen when it's scrolled this far, and this much of the
    /// bottom is covered. What the agent says goes above the foot, so that nothing moves away from
    /// under a hand that is about to press it.
    fn seat(&self, scroll: i32, covered: i32) -> Seat {
        let (Rect { x, y, h, .. }, scene) = (self.content, &self.scene);
        let by = (x, y - scroll);
        let room = h - FOOT - covered;
        // One that would hide most of the page is a part of it like any other.
        let foot = scene.foot.filter(|f| (scene.height - f) <= room * 2 / 3).map(|f| (f, y + room - scene.height));
        Seat { by, foot, side: scene.side.map(|to| (to, y)) }
    }

    /// How much of the bottom the foot of the page takes.
    fn foot_height(&self) -> i32 {
        self.seat(0, self.covered.target()).foot.map_or(0, |(f, _)| self.scene.height - f)
    }

    /// Whether this is History's timeline. A view can have a canvas that calls itself that, but not there.
    pub(crate) fn is_timeline(&self, target: &Target) -> bool {
        self.scene_page == Page::History && matches!(target, Target::Canvas { action, .. } if action["see"] == "line")
    }

    /// Where a hand here is on the page, unless the agent has something in front of it.
    fn reaches(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let on_page = self.content.contains(x, y) && !self.agent.is_open() && !self.agent.covers(x, y);
        on_page.then(|| self.on_page(x, y))
    }

    /// A hand takes hold of the timeline, if that is here.
    fn grab(&mut self, x: i32, y: i32) -> bool {
        let Some((px, py)) = self.reaches(x, y) else { return false };
        let line = self.scene.hits.iter().find(|h| self.is_timeline(&h.target) && h.rect.contains(px, py));
        let Some(rect) = line.map(|h| h.rect) else { return false };
        self.history.grab(px - rect.x, rect.w);
        self.sliding = Some(x);
        true
    }

    pub(crate) fn let_go(&mut self) {
        self.sliding = None;
        self.history.let_go();
    }

    /// Press something of the agent's.
    fn touch(&mut self, touch: Touch, state: &State) -> Option<Intent> {
        match touch {
            Touch::Page(page) => return self.go(page),
            Touch::App(name) => {
                self.agent.hush();
                return self.go(if name == THE_SYSTEM { Page::Home } else { Page::View(name) });
            }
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
            Touch::Offer(Offer::Connect) => {
                self.outside = Some(Outside::Connect);
                return None;
            }
            Touch::Offer(Offer::NotNow) => return Some(Intent::User(Command::AccountSkip { account: GOOGLE.into() })),
            Touch::Send => {
                self.keys = Keys::Prompt;
                return self.send(state);
            }
            touch @ (Touch::Prompt | Touch::Switch | Touch::Talk) => {
                // Who came there by keyboard stays on it, and can switch back.
                if self.keys != Keys::Own(Own::Agent(touch.clone())) {
                    self.keys = Keys::Prompt;
                }
                if matches!(touch, Touch::Switch) {
                    self.agent.set_open(!self.agent.is_open());
                }
            }
            Touch::Stop(turn) => return Some(Intent::User(Command::CancelTurn { turn })),
            Touch::Close(what) => {
                // A notice is in front of what the agent said, which still has to be read.
                if self.notice.take_if(|n| *n == what).is_none() {
                    self.agent.put_away(&what);
                }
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

    /// Whether this one can go any further that way.
    fn can_scroll(&self, n: usize, (dx, dy): (i32, i32)) -> bool {
        let Some(s) = self.scene.scrolls.get(n) else { return false };
        let now = self.scrolled.get(&n).map_or(s.at, |(x, y)| (x.target(), y.target()));
        let room = |now: i32, d: i32, most: i32| d < 0 && now > 0 || d > 0 && now < most;
        room(now.0, dx, s.most.0) || room(now.1, dy, s.most.1)
    }

    /// Scroll one of them.
    fn scroll_box(&mut self, n: usize, (dx, dy): (i32, i32), how: How) {
        let Some(s) = self.scene.scrolls.get(n) else { return };
        // More than once between two pictures, it adds up.
        let (x, y) = self.scrolled.entry(n).or_insert((Ease::rest(s.at.0), Ease::rest(s.at.1)));
        for (e, d, most) in [(x, dx, s.most.0), (y, dy, s.most.1)] {
            let to = e.target().saturating_add(d).clamp(0, most);
            // What is in it is laid out where it is.
            self.travel.moved |= to != e.target();
            match how {
                How::AtOnce => e.push(to - e.target()),
                How::Glide => e.aim(to),
            }
            e.clamp(0, most);
        }
    }

    /// How far each of them is now.
    fn boxes(&self) -> BTreeMap<usize, (i32, i32)> {
        self.scrolled.iter().map(|(n, (x, y))| (*n, (x.get(), y.get()))).collect()
    }

    /// A touchpad or a finger moves what is here by this many pixels.
    pub fn pan(&mut self, x: i32, y: i32, dx: i32, dy: i32) {
        self.slides();
        self.stops_flying();
        self.scrolls(x, y, (dx, dy), How::AtOnce);
    }

    /// The same for the wheel of a mouse, which turns in steps.
    pub fn wheel(&mut self, x: i32, y: i32, dx: i32, dy: i32) {
        self.stops_flying();
        self.scrolls(x, y, (dx, dy), How::Glide);
    }

    /// The pointer moved with its button down. If that began in a text, select up to
    /// here, and in a box that scrolls, take it along.
    pub fn drag(&mut self, x: i32, y: i32) {
        if self.holding(x, y) || self.drags_map(x, y) {
            return;
        }
        if let Some(from) = self.sliding {
            self.history.pull(x.saturating_sub(from));
            self.sliding = Some(x);
            return;
        }
        if let (None, Some((n, at))) = (self.clicked, self.held) {
            self.scroll_box(n, (at.0 - x, at.1 - y), How::AtOnce);
            self.hand.pushed = true;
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
        self.clicked = Some((self.keys.page(), place));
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

    /// The same for a map, which comes closer. Where is only known to about a finger's width.
    fn twice(&mut self, before: Option<(Option<usize>, usize)>, i: usize, at: (i32, i32)) {
        let since = core::mem::take(&mut self.clicked_ms);
        let place = (at.0 / 12) as usize * 10_000 + (at.1 / 12) as usize;
        if since < DOUBLE_MS && before == Some((Some(i), place)) {
            self.closer(i, at);
        } else {
            self.clicked = Some((Some(i), place));
        }
    }

    fn marked_mut(&mut self) -> &mut Selection {
        if self.keys.page().is_some() { &mut self.field_marked } else { &mut self.marked }
    }

    /// The place nearest to the pointer, in the text that has the focus.
    fn place(&self, x: i32, y: i32) -> usize {
        let Some(i) = self.keys.page() else { return self.agent.place(x, y) };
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
        let agent = self.agent.step(ms, self.keys == Keys::App, self.calm) | self.fades.as_mut().is_some_and(|(_, there)| there.step(ms, ARRIVE_MS));
        // Whoever is on it may still be reading, or about to press.
        if self.on_bubble() {
            self.agent.linger(ms);
            if self.notice.is_some() {
                self.notice_ms = self.notice_ms.max(LINGER_MS).saturating_add(ms);
            }
        }
        self.flies(ms);
        let pushed = core::mem::take(&mut self.hand.pushed);
        let boxes = self.scrolled.values_mut().flat_map(|(x, y)| [x, y]);
        let boxed = boxes.fold(false, |moved, e| moved | if self.calm { e.arrive() } else { e.spring(ms, GLIDE_MS) });
        self.travel.moved |= boxed;
        let travelled = self.travel.step(ms, self.calm) | boxed | pushed;
        let shown = self.caret_shown();
        self.caret_ms = self.caret_ms.saturating_add(ms);
        let blinked = self.typing() && shown != self.caret_shown();
        let read = self.notice.is_some() && self.notice_ms <= ms;
        self.notice_ms = self.notice_ms.saturating_sub(ms);
        if read {
            self.notice = None;
        }
        let (covered, turned, scrolled) = if self.calm {
            (self.covered.arrive(), self.night.arrive(), self.scroll.arrive() | self.pull.arrive())
        } else {
            (self.covered.spring(ms, PACE), self.night.spring(ms, NIGHT_MS), self.scroll.spring(ms, GLIDE_MS) | self.pull.spring(ms, PULL_MS))
        };
        let over = self.over_page();
        let kept = self.kept_free();
        let over = (core::mem::replace(&mut self.over_was, over) != over) | (core::mem::replace(&mut self.kept_was, kept) != kept);
        if covered || over {
            self.keep_in_reach();
        }
        if scrolled || agent || pushed {
            self.look_under();
        }
        self.still_ms = if scrolled { 0 } else { self.still_ms.saturating_add(ms) };
        if self.still_ms > BAR_MS {
            self.bar.aim(0);
        }
        let lit = self.over.much.step(ms, HOVER_MS) | self.pressed.much.step(ms, PRESS_MS) | self.bar.step(ms, HOVER_MS);
        let waits = self.wait(ms);
        self.turned_ms = self.turned_ms.saturating_add(ms);
        let turn = if self.calm { 0 } else { (self.turned_ms / (TURN_MS / TURNS as u64) % TURNS as u64) as i32 };
        let spins = core::mem::replace(&mut self.turn, turn) != turn && self.turn_on();
        spins | travelled | turned | agent | over | waits | lit | blinked | read | covered | scrolled | self.glow.step(ms, GLOW_MS) | self.touch.step(ms, TOUCH_MS) | self.arrived.step(ms, ARRIVE_MS)
    }

    /// Turn what turns. Returns whether any of that can be seen.
    fn turn_on(&mut self) -> bool {
        let all = self.scene.spin(self.turn);
        let seen = all.into_iter().map(|r| self.on_screen(r)).filter(|r| !r.is_empty()).map(|r| r.inset(-1));
        let before = self.spots.len();
        let new: Vec<Rect> = seen.collect();
        self.spots.extend(new);
        self.spots.len() > before
    }

    /// Whether there is a caret: keys go to the prompt or to an input.
    fn typing(&self) -> bool {
        match self.keys {
            Keys::Page(i) => matches!(self.scene.hits.get(i), Some(Hit { target: Target::Input { .. }, .. })),
            _ => self.keys == Keys::Prompt,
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
                Target::Canvas { .. } | Target::Map { .. } | Target::Zoom { .. } => false,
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
        let Some(i) = self.keys.page() else { return self.agent.caret_at(self.marked.caret) };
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
        (self.scroll.target() <= 0, self.scroll.target() >= self.ends_page())
    }

    fn caret_shown(&self) -> bool {
        (self.caret_ms / BLINK_MS).is_multiple_of(2)
    }

    /// A keyboard on the screen covers this much of the bottom, or will in a
    /// moment. What is there moves along, and the picture keeps its size.
    pub fn cover(&mut self, height: i32) {
        // Next to a keyboard, the pill needs less air than at the edge of the screen.
        let height = (height - (agent::BOTTOM - agent::OVER_KEYBOARD)).max(0);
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

    /// Whether all of the page can be seen at once.
    fn fits(&self) -> bool {
        self.ends_page() == 0
    }

    /// Where the maps on the page are, as it was last drawn. Whoever knows how fingers move leaves these to go any way.
    pub fn maps(&self) -> Vec<Rect> {
        if self.agent.is_open() {
            return Vec::new();
        }
        let maps = self.scene.hits.iter().filter(|h| matches!(h.target, Target::Map { .. }));
        maps.flat_map(|h| self.agent.uncovered(self.on_screen(h.rect))).filter(|r| !r.is_empty()).collect()
    }

    /// How far it scrolls once nothing moves any more.
    fn ends_page(&self) -> i32 {
        self.most_scroll(self.covered.target() + self.kept_free())
    }

    /// Whoever is at the end of a page that is read from there, such as a conversation, stays
    /// there when it grows. Whoever reads further up stays where they are.
    fn follow(&mut self, old: &Node, at_end: bool, before: &Scene) {
        let began = before.begins;
        let about = |n: &Node| if let Node::Frame(f) = n { f.follow.clone() } else { String::new() };
        let (was, is, end) = (if self.scene_page == self.page { about(old) } else { String::new() }, about(&self.tree), self.ends_page());
        let tapped = if *old == self.tree { None } else { self.tapped_at.take() };
        if was != is {
            if was.is_empty() {
                self.listed = self.scroll.target();
            } else {
                // Whoever read further up comes back to there, such as after a look at what changed.
                self.read_at = (!at_end).then(|| (was, self.scroll.target()));
            }
            let read = self.read_at.as_ref().filter(|(about, _)| *about == is).map(|(_, y)| *y);
            self.scroll = Ease::rest(if is.is_empty() { self.listed } else { read.unwrap_or(end) });
        } else if !is.is_empty() && at_end && began.is_none() {
            // What someone just opened doesn't run away from under their hand.
            let stays = tapped.is_some_and(|r| self.scene.hits.iter().any(|h| (h.rect.x, h.rect.y) == (r.x, r.y)));
            if !stays {
                self.scroll.aim(end);
            }
        } else if self.scene_page == self.page && matches!(self.page, Page::View(_)) && (*old != self.tree || self.scene.pictures_turned_out(before)) {
            self.hold_still(before);
        }
        // It comes a moment after the rest of its page.
        if let Some(y) = self.scene.begins.filter(|_| began.is_none()) {
            // With some of what comes before it.
            self.scroll = Ease::rest((y - self.content.h / 4).clamp(0, end.max(0)));
        }
    }

    /// Something further up may have come or gone. What someone reads stays under their eyes, so the
    /// page moves along with most of the words that are in sight and still there.
    fn hold_still(&mut self, before: &Scene) {
        let top = self.scroll.get();
        if top <= 0 {
            return;
        }
        // Words that are there twice say nothing about where they went.
        fn places(says: &[Said]) -> BTreeMap<&str, Option<&Said>> {
            let mut all = BTreeMap::new();
            for s in says {
                all.entry(&*s.text).and_modify(|p| *p = None).or_insert(Some(s));
            }
            all
        }
        let end = (top + self.content.h - self.covered.get()).min(before.foot.unwrap_or(i32::MAX));
        let now = places(&self.scene.says);
        let mut went = BTreeMap::<i32, usize>::new();
        for (text, was) in places(&before.says) {
            let Some(was) = was.filter(|s| !s.rect.is_empty() && s.rect.y + s.rect.h > top && s.rect.y < end && before.side.is_none_or(|to| s.rect.x >= to)) else { continue };
            if let Some(is) = now.get(text).copied().flatten() {
                *went.entry(is.at.1 - was.at.1).or_default() += 1;
            }
        }
        let all: usize = went.values().sum();
        if let Some((by, _)) = went.into_iter().find(|(_, n)| n * 2 > all) {
            self.scroll.push(by);
        }
    }

    /// Whether the page is on the move, so that what can wait should.
    pub fn scrolls_now(&self) -> bool {
        self.still_ms < STILL_MS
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
        if let Some(h) = self.keys.page().and_then(|i| self.scene.hits.get(i)).cloned() {
            let mut rect = h.rect;
            if let Some((n, r, s)) = h.inside.and_then(|(n, r)| Some((n, r, *self.scene.scrolls.get(n)?))) {
                let to = |at: i32, room: i32, from: i32, size: i32| if from < at { from - 12 } else if from + size > at + room { (from + size + 12 - room).min(from) } else { at };
                let now = self.scrolled.get(&n).map_or(s.at, |(x, y)| (x.target(), y.target()));
                self.scroll_box(n, (to(now.0, s.rect.w, r.x, r.w) - now.0, to(now.1, s.rect.h, r.y, r.h) - now.1), How::AtOnce);
                if rect.is_empty() {
                    rect = s.rect;
                }
            }
            let h = Hit { rect, ..h };
            let (foot, seat) = (self.foot_height(), self.seat(0, self.covered.target()));
            // It's always in sight.
            if seat.is_foot(h.rect) || seat.is_side(h.rect) {
                return;
            }
            let (at, room) = (self.scroll.target(), self.content.h - self.covered.target() - self.kept_free() - FOOT - foot);
            if h.rect.y < at {
                self.scroll.aim((h.rect.y - 12).max(0));
            } else if h.rect.y + h.rect.h > at + room {
                self.scroll.aim(h.rect.y + h.rect.h + 12 - room);
            }
        }
    }

    /// Draw what is new since the last time, on the same canvas. Returns the
    /// parts of the screen that may have changed. The second is only for the bar at the side: on a wide
    /// screen, all that is between that and the page would take most of the time while it scrolls.
    pub fn draw(&mut self, state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts) -> [Rect; 2] {
        self.sync(state);
        self.seen_now = now;
        let t = Theme::named(&state.theme);
        // Nobody saw another theme before, so the sun or moon is just there.
        let first = self.wall.0.is_empty();
        if self.wall.0 != state.theme || self.wall.1 != (c.size, c.scale()) {
            self.wall = (state.theme.clone(), (c.size, c.scale()), wallpaper(&t, c.size.w * c.scale(), c.size.h * c.scale()));
            self.forget();
        }
        self.agent.hear(status.saying);
        if core::mem::replace(&mut self.asks, status.asks) != status.asks && status.asks {
            // The question is in the bubble, which an open conversation hides.
            self.agent.set_open(false);
        }
        let above = self.above().map(|(_, name)| name);
        let (line, back, sky, settle) = status_line(state, now, status, above, c.size.w, fonts, &t);
        (self.back, self.settle) = (back, settle);
        self.night.aim(night(state));
        if first {
            self.night.arrive();
        }
        if (&self.line, self.sky) != (&line, sky) {
            (self.line, self.sky) = (line, sky);
            self.stale = self.stale.around(&Rect::new(0, 0, c.size.w, TOP));
        }
        let working = !state.turns.is_empty() && state.network.is_some() && !status.asks;
        self.glow.aim(if working { 256 } else { 0 });
        self.lay_out(state, now, c.size, fonts, &t);
        self.draw_moved(state, c, fonts)
    }

    /// The canvas is a new one, so the next time draw all of it.
    pub fn forget(&mut self) {
        self.stale = self.wall.1 .0;
    }

    /// Draw again what `glide` moved, when nothing else is new.
    pub fn draw_moved(&mut self, state: &State, c: &mut Canvas, fonts: &mut Fonts) -> [Rect; 2] {
        let t = Theme::named(&state.theme);
        // Where a map looks is a part of the page.
        if core::mem::take(&mut self.travel.moved) {
            self.lay_out(state, self.seen_now, c.size, fonts, &t);
        }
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
        if look[3] != self.look[3] || look[3] < 256 {
            self.stale = self.stale.around(&self.around_content());
        } else if look[1..3] != self.look[1..3] {
            self.stale = self.stale.around(&self.column());
        }
        // Where the page fades out moves with the keyboard, and the bar is at the side.
        let foot = |[_, _, _, _, covered, _, over]: [i32; 7]| Rect::new(0, c.size.h - covered - over - FOOT, c.size.w, covered + over + FOOT).intersect(&self.around_content());
        if (look[4], look[6]) != (self.look[4], self.look[6]) {
            self.stale = self.stale.around(&foot(look)).around(&foot(self.look));
        }
        let bar = Rect::new(c.size.w - BAR_W, TOP, BAR_W, c.size.h - TOP);
        let mut beside = if look[4..6] != self.look[4..6] || look[5] > 0 && look[2] != self.look[2] { bar } else { Rect::default() };
        let seated = self.seat(look[2], look[4]);
        if seated.foot != self.seated.foot || seated.foot.is_some() && look[6] != self.look[6] {
            self.stale = self.stale.around(&self.around_content());
        }
        self.seated = seated;
        self.look = look;
        let to_end = self.way_to_end();
        if to_end != self.to_end {
            self.stale = self.stale.around(&self.to_end.inset(-16)).around(&to_end.inset(-16)).intersect(&c.size);
            self.to_end = to_end;
        }
        let lit = [self.over.glow(OVER), self.pressed.glow(PRESSED)];
        for (old, new) in self.lit.into_iter().zip(lit).filter(|(old, new)| old != new) {
            self.stale = self.stale.around(&self.lights(old)).around(&self.lights(new));
        }
        self.lit = lit;
        if core::mem::replace(&mut self.night_was, self.night.get()) != self.night_was {
            self.stale = self.stale.around(&self.sky);
        }
        let (ringed, pick) = match &self.keys {
            Keys::Own(Own::Agent(touch)) => (None, Some(touch)),
            Keys::Own(own) => (Some(own.clone()), None),
            _ => (None, None),
        };
        if self.ringed != ringed {
            self.ringed = ringed;
            self.stale = self.stale.around(&Rect::new(0, 0, c.size.w, TOP)).around(&self.to_end.inset(-RING));
        }
        let caret = self.scene.show_caret(self.caret_shown(), &t);
        self.stale = self.stale.around(&self.stains(caret));
        // What turns is small, and can be anywhere, so each is drawn by itself. What is behind the glass goes with that.
        let mut spots = core::mem::take(&mut self.spots);
        spots.retain(|r| !r.intersect(&c.size).is_empty() && r.intersect(&self.stale) != *r);
        if self.agent.is_near(&spots) || spots.len() > 40 {
            self.stale = spots.drain(..).fold(self.stale, |all, r| all.around(&r));
        }
        // By itself, unless something else is there too.
        if self.stale.x + self.stale.w > bar.x || !self.agent.leaves(&bar, c.size) {
            self.stale = self.stale.around(&core::mem::take(&mut beside));
        }
        let stale = core::mem::take(&mut self.stale).intersect(&c.size);
        let mut drawn = core::mem::take(&mut self.drawn);
        drawn.resize(self.wall.2.len(), 0);
        let n = c.scale();
        for r in spots.iter().map(|r| r.intersect(&c.size)).chain([stale, beside]).filter(|r| !r.is_empty()) {
            Canvas::sharp(&mut drawn, c.size.w, c.size.h, (c.size.w * n) as usize, n).clipped(r, |c| self.paint(r, c, fonts, &t));
        }
        self.drawn = drawn;
        spots.iter().chain([&beside]).filter(|r| !r.is_empty()).for_each(|r| c.put(*r, c.size, &self.drawn));
        self.waved = self.waved.filter(|_| self.waved == state.tour);
        self.hinted = state.tour.filter(|_| !self.asks && self.waved.is_none());
        let question = self.asks.then(|| (ASKS.into(), Vec::from([Offer::Connect, Offer::NotNow])));
        let talk = Talk {
            hint: question.or_else(|| self.hinted.and_then(|t| self.hint(t, state))),
            asks: self.asks,
            prompt: &self.prompt,
            marked: self.marked.within(&self.prompt),
            notice: self.notice.as_deref(),
            active: self.keys == Keys::Prompt,
            pick,
            lit: self.lit,
            caret: self.caret_shown(),
            playing: self.keys == Keys::App,
            fading: self.fades.as_ref().is_some_and(|(_, there)| there.get() < 256),
            covered: (self.covered.get(), self.covered.target()),
            page: &self.page,
            foot: seated.top().map(|y| y - RING),
        };
        let drawn = self.agent.draw(state, &talk, (&self.drawn, stale), c, fonts, &t);
        let now = if self.fades.is_some() { c.read(c.size) } else { Vec::new() };
        match self.fades.take_if(|(old, there)| there.get() == 256 || old.len() != now.len()) {
            Some(_) => {}
            None => if let Some((old, there)) = &self.fades {
                c.fade(c.size, c.size, old, &now, there.get() as u32);
            }
        }
        [spots.iter().fold(drawn, |all, r| all.around(&r.intersect(&c.size))), beside]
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

    /// Where the button stands that leads to the end of a conversation, if there is more than a glance to go.
    fn way_to_end(&self) -> Rect {
        let follows = matches!(&self.tree, Node::Frame(f) if !f.follow.is_empty());
        let far = self.most_scroll(self.covered.target() + self.kept_was) - self.scroll.target() > END_FAR;
        match self.seated.end(self.look[6]) {
            Some(y) if follows && far && !self.agent.is_open() => Rect::new((self.wall.1 .0.w + self.scene.side.map_or(0, |to| self.content.x + to) - END_W) / 2, y - RING - END_W - 6, END_W, END_W),
            _ => Rect::default(),
        }
    }

    /// The content, and the light around its cards.
    fn around_content(&self) -> Rect {
        let size = self.wall.1 .0;
        // The shadows of cards go past its sides, and the bar is at the edge of the screen.
        Rect::new(0, TOP, size.w, size.h - TOP)
    }

    /// Where the page itself is, with the shadows and the lights around its cards. All that moves when it scrolls.
    fn column(&self) -> Rect {
        let Rect { x, w, .. } = self.content;
        // What is at its side stays where it is.
        let from = self.scene.side.map_or(x - REACH, |to| x + to);
        Rect::new(from, 0, x + w + REACH - from, i32::MAX).intersect(&self.around_content())
    }

    /// Where this part of the page was last drawn, as far as it can be seen.
    fn on_screen(&self, r: Rect) -> Rect {
        let edge = self.seated.end(self.look[6]).unwrap_or(i32::MAX);
        let on = self.seated.place(r).intersect(&self.content);
        // What is behind the foot can't be seen.
        if self.seated.is_foot(r) || self.seated.is_side(r) { on } else { Rect { h: on.h.min(edge.saturating_sub(on.y)).max(0), ..on } }
    }

    /// The same, with what may stand out from it.
    fn stains(&self, r: Rect) -> Rect {
        if r.is_empty() {
            return r;
        }
        // It can reach from the side into the rest.
        if let Some((to, _)) = self.seated.side.filter(|(to, _)| r.x < *to && r.x + r.w > *to) {
            return self.stains(Rect { w: to - r.x, ..r }).around(&self.stains(Rect { x: to, w: r.x + r.w - to, ..r }));
        }
        let mut on = self.seated.place(r);
        if self.seated.is_side(r) {
            return on.inset(-RING).intersect(&self.around_content());
        }
        // It can reach from the page into its foot.
        if let Some((f, _)) = self.seated.foot.filter(|(f, _)| r.y < *f && r.y + r.h > *f) {
            on = Rect { h: f - r.y, ..on }.around(&self.seated.place(Rect::new(r.x, f, r.w, r.y + r.h - f)));
        }
        on.inset(-RING).intersect(&self.around_content())
    }

    /// Work out what the page shows now, and which part of it that changes.
    fn lay_out(&mut self, state: &State, now: u64, full: Rect, fonts: &mut Fonts, t: &Theme) {
        let widest = full.w - 2 * PAD;
        let at_end = self.ends_page() <= self.scroll.target();
        let live = Live(state, now);
        let tree = match &self.page {
            Page::View(name) => match (&self.app, state.views.get(name)) {
                (Some(app), Some(v)) => app.tree(v, &live),
                (None, Some(v)) => v.tree.clone(),
                _ => Node::Column { children: Vec::new() },
            },
            Page::History => {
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
        let shown = match &self.page {
            Page::View(name) => state.views.get(name).map(|v| &**v),
            Page::History => self.history.view(),
            _ => None,
        };
        let live = Here { live: &live, view: shown, travel: &self.travel };
        let old = core::mem::replace(&mut self.tree, tree);
        let most = match self.page {
            Page::Home | Page::View(_) => self.tree.page(),
            // Lines of text shouldn't get longer than eyes can follow.
            _ => READING,
        };
        let w = if self.tree.beside(widest) { widest } else { widest.min(most) };
        let before = (self.content, self.around_content());
        let top = if self.tree.is_titled() { TOP } else { TOP + BARE };
        self.content = Rect::new((full.w - w) / 2, top, w, full.h - top);
        let size = (w, self.content.h - BARE);
        // Before the page, because the maps that count are those of what is laid out last.
        self.end_button = layout(&to_end(END_W), END_W, fonts, t, &live, &BTreeMap::new(), None);
        let boxes = self.boxes();
        let mut scene = layout_scrolled(&self.tree, size, fonts, t, &live, &self.fields, self.keys.page().map(|i| (i, self.field_marked)), &boxes);
        if self.keys.page().is_some() && self.scene_page != self.page {
            // It went with its page.
            self.keys = Keys::Gone(0);
            scene = layout_scrolled(&self.tree, size, fonts, t, &live, &self.fields, None, &boxes);
        } else if let Some(i) = self.keys.page().filter(|_| old != self.tree || !scene.hits.iter().map(|h| &h.target).eq(self.scene.hits.iter().map(|h| &h.target))) {
            let (old, new) = (Things::of(&self.scene), Things::of(&scene));
            self.keys = old.follow(i, &new).map_or_else(|| Keys::Gone(old.after(i, &new)), Keys::Page);
            if self.keys != Keys::Page(i) {
                scene = layout_scrolled(&self.tree, size, fonts, t, &live, &self.fields, self.keys.page().map(|i| (i, self.field_marked)), &boxes);
            }
        }
        if let Some(i) = asks_focus(&self.tree).filter(|name| self.came && asks_focus(&old) != Some(name)).and_then(|name| scene.hits.iter().position(|h| matches!(&h.target, Target::Input { name: n, .. } if n == name))) {
            (self.keys, self.field_marked, self.came) = (Keys::Page(i), Selection::at(usize::MAX), false);
            scene = layout_scrolled(&self.tree, size, fonts, t, &live, &self.fields, Some((i, self.field_marked)), &boxes);
        }
        // An app put another text there, so the caret isn't where it was in it.
        let says = |s: &Scene, i: usize| match s.hits.get(i).map(|h| &h.target) {
            Some(Target::Input { name, value, .. }) if !self.fields.contains_key(name) => Some((name.clone(), value.clone())),
            _ => None,
        };
        if let Some((i, (name, value))) = self.keys.page().and_then(|i| Some((i, says(&scene, i)?))) {
            let before = self.scene.hits.iter().find_map(|h| match &h.target {
                Target::Input { name: n, value, .. } if *n == name => Some(value),
                _ => None,
            });
            if before.is_some_and(|b| *b != value) {
                self.field_marked = Selection::at(usize::MAX);
                scene = layout_scrolled(&self.tree, size, fonts, t, &live, &self.fields, Some((i, self.field_marked)), &boxes);
            }
        }
        scene.show_caret(self.caret_shown(), t);
        scene.spin(self.turn);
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
        self.follow(&old, at_end, &old_scene);
        self.scene_page = self.page.clone();
        self.keep_in_reach();
        self.press_goes_along();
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
        let lower = scroll - if self.calm { 0 } else { self.from } * (256 - arrived) / 256;
        let seat = self.seat(lower, covered);
        // Where the foot of the page begins, and what the page fades out into above that.
        let end = seat.end(over).map_or(0, |y| y - RING);
        let last = Rect::new(0, end - MELTS, c.size.w, MELTS).intersect(&r);
        let top = top.intersect(&r);
        let (above, below, under) = (c.read(top), c.read(foot), c.read(last));
        // Behind the foot there is only the wallpaper. On a short page it isn't where it would be.
        let aside = seat.side.map_or(0, |(to, _)| self.content.x + to);
        let main = Rect::new(aside, 0, c.size.w - aside, c.size.h);
        let page = (Rect { h: seat.foot.map_or(c.size.h, |(f, _)| end.min(seat.by.1 + f)), ..main }, seat.by.1);
        let its_foot = seat.foot.map(|(f, by)| (Rect { y: f + by, h: c.size.h - f - by, ..main }, by));
        let its_side = seat.side.map(|(_, y)| (Rect { x: 0, w: aside, ..main }, y));
        let cut = |r: Rect, (part, _): (Rect, i32)| r.intersect(&part);
        let seen = [Some(page), its_foot, its_side].into_iter().flatten().map(|p| (Rect { x: self.content.x, ..cut(self.content, p) }, cut(self.content, p).y - p.1));
        let parts = self.scene.parts(c, fonts, &seen.collect::<Vec<_>>());
        let mut part = |c: &mut Canvas, p: (Rect, i32)| {
            let (by, content, around) = ((self.content.x, p.1), cut(self.content, p), cut(self.around_content(), p));
            c.clipped(around, |c| self.scene.lift(c, by, t));
            c.clipped(content, |c| parts.draw(c, fonts, Rect { x: by.0, w: content.x + content.w - by.0, ..content }, content.y - by.1));
            c.clipped(around, |c| self.scene.draw_ring(c, by, t));
            c.clipped(content, |c| {
                for Glow { rect, radius, much, .. } in self.lit.iter().filter(|l| l.on == On::Page && l.much > 0) {
                    self.scene.light(c, by, *rect, *radius, *much as u32, t);
                }
            });
            if touch > 0 {
                c.clipped(around, |c| self.scene.light_cards(c, by, &self.touched, touch as u32, t));
            }
        };
        if !r.intersect(&self.column()).is_empty() {
            part(c, page);
        }
        match its_foot {
            None => {
                // Gone before the pill begins, or before the bubble above it.
                let end = c.size.h - covered - over.max(PILL_MIDDLE - agent::BOTTOM) - PILL_MIDDLE;
                c.melt(foot, &below, (end - 40, end));
            }
            Some(foot) => {
                c.melt(last, &under, (end - MELTS, end));
                part(c, foot);
            }
        }
        c.melt(top, &above, (self.content.y + 24, self.content.y));
        // Last, because what the rest fades into doesn't touch it.
        if let Some(side) = its_side {
            part(c, side);
        }
        if self.to_end.w > 0 {
            c.clipped(self.to_end, |c| self.end_button.draw(c, fonts, self.to_end, 0));
        }
        if bar > 0 {
            let side = Rect::new(c.size.w - BAR_W, TOP, BAR_W, c.size.h - TOP - covered);
            self.scene.draw_bar(c, side, (scroll, self.content.h - covered, self.scene.height + FOOT), bar as u32, t);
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
            Some(Own::Theme) => self.sky_shape(),
            Some(Own::Settle) => self.settle_shape(),
            Some(Own::End) => self.to_end,
            _ => Rect::default(),
        };
        if !ring.is_empty() {
            c.ring(ring, 16, 2, t.accent);
        }
        if self.back.w > 0 {
            c.icon(fonts, "chevron-left", Rect::new(PAD - 6, 15, 18, 18), t.text);
        }
        let sky = self.sky_shape();
        c.sky((sky.x + sky.w / 2, sky.y + sky.h / 2), self.night_was, t.text);
        for (x, style, color, text) in &self.line {
            c.text(fonts, *style, *x, if *style == Style::BODY { 13 } else { 16 }, *color, text);
        }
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

/// Where the agent's light falls into the room while it works.
fn light(full: Rect) -> Rect {
    let h = full.h * 9 / 10;
    // On a phone it's wider than the screen, or it would be a column.
    let w = (full.w * 9 / 10).max(h);
    Rect::new((full.w - w) / 2, full.h - h / 2, w, h)
}

/// Where between the sun and the moon the theme is.
fn night(state: &State) -> i32 {
    if Theme::named(&state.theme).light { 0 } else { 256 }
}

/// Where a piece of text starts, how it looks, and what it says.
type Word = (i32, Style, u32, String);

/// The input that wants the focus once it's there.
fn asks_focus(tree: &Node) -> Option<&str> {
    let mut found = None;
    tree.walk(&mut |n| if let Node::Input { name, focus: true, .. } = n { found = found.or(Some(name.as_str())) });
    found
}

/// One quiet line at the top: the way back, and what the machine itself is doing. Also
/// returns where to press for the way back, for the other theme, and to settle what needs an answer.
fn status_line(state: &State, now: u64, status: Status, above: Option<&str>, w: i32, fonts: &mut Fonts, t: &Theme) -> (Vec<Word>, Rect, Rect, Rect) {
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
    // The corner is for whichever comes first.
    let sky = Rect::new(back.w, 0, if back.w > 0 { TOUCH } else { PAD + 32 }, TOP);
    x = sky.x + sky.w + 4;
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
    let held = |e: &&Effect| matches!(e.state, EffectState::Waiting { .. }) && e.kind.needs_network() && !e.kind.watches();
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
    (line, back, sky, settle.unwrap_or_default())
}
