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
mod history;

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use agent::{nearest, Agent, Offer, Talk, Touch, FOOT, PACE};
use apps::Shown;
pub use demo::{Demo, Outside};
use ease::Ease;
pub use edit::{Edit, To};
use fos_harness::{Command, Effect, EffectKind, EffectState, Live, Past, State, Tour, Web, When, FILES_LISTED};
use fos_ui::{fill_action, layout_scrolled, wallpaper, Canvas, Fonts, Hit, InputLine, Node, Rect, Scene, Selection, Style, Target, Theme, Tone};
use history::{History, Look};
use serde_json::{json, Value};

/// Height of the status line.
const TOP: i32 = 48;
const WIDEST: i32 = 1080;
const PAD: i32 = 24;
/// Time in which a scroll covers about two thirds of what is left.
const GLIDE_MS: i64 = 45;
/// How the light fades from what the agent changed.
const TOUCH_MS: i64 = 500;
/// How a page comes in, and from how far below.
const ARRIVE_MS: i64 = 130;
const ARRIVE: i32 = 36;
/// How the room lights up while the agent works.
const GLOW_MS: i64 = 220;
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

pub struct Shell {
    /// Which of the machine's screens this is.
    screen: u64,
    prompt: String,
    /// What is selected in the prompt.
    marked: Selection,
    page: Page,
    /// Index into the page's hits. `None` means the prompt has focus.
    focus: Option<usize>,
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
    /// How far each box on the page that scrolls is, by its place in `Scene::scrolls`.
    scrolled: BTreeMap<usize, (i32, i32)>,
    /// The box that the pointer drags along, and where it was.
    held: Option<(usize, (i32, i32))>,
    /// How much a phone's keyboard covers at the bottom, on its way as the keyboard is.
    covered: Ease,
    seen_open: u64,
    /// The opening that we said has ended. Elsewhere, it takes a while until the state shows that.
    left: Option<u64>,
    /// Whether we said that the tour has ended, which takes as long.
    toured: bool,
    notice: Option<String>,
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
    /// The wallpaper with its theme and size, and the page drawn on it.
    wall: (String, Rect, Vec<u32>),
    drawn: Vec<u32>,
    /// What `drawn` shows of the light in the room, the touched cards, the scroll and the page coming in.
    look: (i32, i32, i32, i32),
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
            fields: BTreeMap::new(),
            field_marked: Selection::default(),
            clip: None,
            clicked: None,
            clicked_ms: 0,
            caret_ms: 0,
            scroll: Ease::default(),
            scrolled: BTreeMap::new(),
            held: None,
            covered: Ease::default(),
            seen_open: opened_at(state, screen),
            left: None,
            toured: false,
            notice: None,
            agent: Agent::new(state),
            glow: Ease::default(),
            touched: Vec::new(),
            touch: Ease::default(),
            arrived: Ease::rest(256),
            noticed: state.events,
            wall: Default::default(),
            drawn: Vec::new(),
            look: Default::default(),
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
        self.notice = Some(text);
    }

    /// Go on as this screen, on a machine that may not have heard what we last told it.
    pub fn move_to(&mut self, screen: u64) {
        (self.screen, self.left, self.toured) = (screen, None, false);
    }

    /// What pressing Enter would do, if a button has the focus.
    pub fn focused(&self) -> Option<&Value> {
        match &self.scene.hits.get(self.focus?)?.target {
            Target::Button { action } | Target::Canvas { action, .. } => Some(action),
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
        if self.page != page {
            self.fields.clear();
        }
        self.welcomed |= page == Page::About;
        self.page = page;
        self.focus = None;
        self.scroll = Ease::default();
        self.scrolled.clear();
        self.held = None;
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
            app.sync(view, state);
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
        self.show(page);
        None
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
        let free = self.focus.is_none() && !self.agent.is_open() && (self.playing || self.prompt.is_empty());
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
            Key::Agent if self.focus.is_none() && !self.playing => self.agent.set_open(!self.agent.is_open()),
            Key::Agent => {
                self.focus = None;
                self.playing = false;
            }
            Key::Esc if self.agent.is_open() => self.agent.set_open(false),
            Key::Esc => {
                self.agent.hush();
                self.focus = None;
                self.playing = false;
                self.notice = None;
            }
            Key::Tab | Key::BackTab => {
                self.agent.set_open(false);
                let n = self.scene.hits.len();
                self.focus = match (self.focus, key == Key::Tab) {
                    (None, true) => (n > 0).then_some(0),
                    (None, false) => n.checked_sub(1),
                    (Some(i), true) => (i + 1 < n).then_some(i + 1),
                    (Some(i), false) => i.checked_sub(1),
                };
                // Typing replaces what was in it.
                self.field_marked = Selection::ALL;
                self.reveal_focus();
            }
            Key::Up if self.move_line(-1) => {}
            Key::Down if self.move_line(1) => {}
            Key::Up => self.scroll_by(-60),
            Key::Down => self.scroll_by(60),
            Key::PageUp => self.scroll_by(-400),
            Key::PageDown => self.scroll_by(400),
            Key::F(1) => return self.go(Page::Home),
            Key::F(2) => return self.go(Page::Files),
            Key::F(3) => return self.go(Page::History),
            Key::F(4) => return self.go(Page::Help),
            Key::F(_) => {}
            Key::Left if self.walks_through_time() => self.history.see(Look::Earlier),
            Key::Right if self.walks_through_time() => self.history.see(Look::Later),
            Key::Left => self.edit(Edit::Move(To::Left)),
            Key::Right => self.edit(Edit::Move(To::Right)),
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

    fn edit(&mut self, edit: Edit) {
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
        match self.focus {
            Some(i) => self.press(i, None, state),
            None => self.send(state),
        }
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

    /// On Home, a suggestion goes to the prompt first, where everything is asked.
    fn suggested<'a>(&self, action: &'a Value) -> Option<&'a str> {
        action["suggest"].as_str().filter(|_| self.scene_page == Page::Home)
    }

    /// Put this in the prompt, to be sent or changed.
    fn suggest(&mut self, text: &str) {
        self.agent.set_open(false);
        self.agent.hush();
        self.welcomed = true;
        self.prompt = text.into();
        self.marked = Selection::at(text.len());
        (self.focus, self.playing, self.notice, self.caret_ms) = (None, false, None, 0);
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
                    self.notice = Some("Nothing is running.".into());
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
            self.notice = Some(format!("I can't run \"/{line}\". Type /help to see the commands."));
        }
        command.map(Intent::User)
    }

    /// `at` is where on the control the pointer was.
    fn press(&mut self, i: usize, at: Option<(i32, i32)>, state: &State) -> Option<Intent> {
        let hit = self.scene.hits.get(i)?;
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
            Target::Button { action } | Target::Canvas { action, .. } => {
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
                let action = fill_action(action, &self.fields)?;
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
        self.held = None;
        match self.agent.click(x, y) {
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
                match touch {
                    Touch::Prompt => {
                        self.point(x, y);
                        self.double(before);
                    }
                    Touch::Switch => self.agent.set_open(!self.agent.is_open()),
                    _ => {}
                }
                return None;
            }
            Touch::Elsewhere if self.agent.is_open() => {
                self.agent.set_open(false);
                return None;
            }
            Touch::Elsewhere => {}
        }
        if self.content.contains(x, y) {
            let (px, py) = (x - self.content.x, y - self.content.y + self.scroll.get());
            self.held = self.scrolls_at(x, y).last().map(|n| (n, (x, y)));
            // What is drawn last is on top.
            let Some(i) = self.scene.hits.iter().rposition(|h| h.rect.contains(px, py)) else {
                self.playing = self.app.as_ref().is_some_and(|a| a.wants_keys());
                self.focus = self.focus.filter(|_| !self.playing);
                return None;
            };
            let r = self.scene.hits[i].rect;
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

    /// The boxes that scroll here, from the outer to the inner one.
    fn scrolls_at(&self, x: i32, y: i32) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let (x, y) = (x - self.content.x, y - self.content.y + self.scroll.get());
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
        let on_page = self.content.contains(x, y) && !self.agent.is_open() && !self.agent.covers(x, y);
        let boxes: Vec<usize> = if on_page { self.scrolls_at(x, y).rev().collect() } else { Vec::new() };
        if dx != 0 {
            boxes.iter().any(|n| self.scroll_box(*n, (dx, 0)));
        }
        if dy != 0 && !boxes.iter().any(|n| self.scroll_box(*n, (0, dy))) {
            self.scroll_by(dy);
        }
    }

    /// The pointer moved with its button down. If that began in a text, select up to
    /// here, and in a box that scrolls, take it along.
    pub fn drag(&mut self, x: i32, y: i32) {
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
                let y = y - self.content.y + self.scroll.get() - rect.y;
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
        let agent = self.agent.step(ms, self.playing);
        let shown = self.caret_shown();
        self.caret_ms = self.caret_ms.saturating_add(ms);
        let blinked = self.typing() && shown != self.caret_shown();
        let covered = self.covered.step(ms, PACE);
        let scrolled = self.scroll.step(ms, GLIDE_MS);
        if covered {
            self.keep_in_reach();
        }
        agent | blinked | covered | scrolled | self.glow.step(ms, GLOW_MS) | self.touch.step(ms, TOUCH_MS) | self.arrived.step(ms, ARRIVE_MS)
    }

    /// Whether there is a caret: keys go to the prompt or to an input.
    fn typing(&self) -> bool {
        match self.focus {
            Some(i) => matches!(self.scene.hits.get(i), Some(Hit { target: Target::Input { .. }, .. })),
            None => !self.playing,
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
                Target::Button { action } => self.suggested(action).is_some(),
                Target::Canvas { .. } => false,
            };
            texts.extend(self.scene.hits.iter().filter(types).flat_map(|h| self.agent.uncovered(self.on_screen(h.rect))));
        }
        texts.retain(|r| !r.is_empty());
        texts
    }

    fn caret_shown(&self) -> bool {
        (self.caret_ms / BLINK_MS).is_multiple_of(2)
    }

    /// The mouse wheel turned, by this many pixels.
    pub fn wheel(&mut self, d: i32) {
        self.scroll_by(d);
    }

    fn scroll_by(&mut self, d: i32) {
        if self.agent.is_open() {
            let to = self.agent.scroll.target().saturating_sub(d);
            self.agent.scroll.aim(to.max(0));
        } else {
            self.scroll.aim(self.scroll.target().saturating_add(d).clamp(0, self.most_scroll(self.covered.target())));
        }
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

    /// How far the page scrolls when this much of it is covered.
    fn most_scroll(&self, covered: i32) -> i32 {
        (self.scene.height + FOOT + covered - self.content.h).max(0)
    }

    /// How high a screen has to be to show all of the page that was drawn last.
    pub fn full_height(&self) -> i32 {
        TOP + self.scene.height + FOOT
    }

    /// While a keyboard goes away, the end of the page comes down with it.
    fn keep_in_reach(&mut self) {
        let (now, then) = (self.covered.get(), self.covered.target());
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
            let (at, room) = (self.scroll.target(), self.content.h - self.covered.target() - FOOT);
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
        if self.wall.0 != state.theme || self.wall.1 != c.size {
            self.wall = (state.theme.clone(), c.size, wallpaper(&t, c.size.w, c.size.h));
            self.forget();
        }
        self.agent.hear(status.saying);
        let line = status_line(state, now, status, c.size.w, fonts, &t);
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
        self.stale = self.wall.1;
    }

    /// Draw again what `glide` moved, when nothing else is new.
    pub fn draw_moved(&mut self, state: &State, c: &mut Canvas, fonts: &mut Fonts) -> Rect {
        let t = Theme::named(&state.theme);
        let look = (self.glow.get(), self.touch.get().min(256), self.scroll.get(), self.arrived.get());
        if look.0 != self.look.0 {
            self.stale = self.stale.around(&light(c.size));
        }
        // Until the page has come in, what is on it isn't where it will be.
        if (look.1, look.2) != (self.look.1, self.look.2) || look.3.min(self.look.3) < 256 {
            self.stale = self.stale.around(&self.around_content());
        }
        self.look = look;
        let caret = self.scene.show_caret(self.caret_shown(), &t);
        self.stale = self.stale.around(&self.on_screen(caret));
        let stale = core::mem::take(&mut self.stale).intersect(&c.size);
        let mut drawn = core::mem::take(&mut self.drawn);
        drawn.resize(self.wall.2.len(), 0);
        Canvas::new(&mut drawn, c.size.w, c.size.h, c.size.w as usize).clipped(stale, |c| self.paint(stale, c, fonts, &t));
        self.drawn = drawn;
        let hint = state.tour.and_then(|t| self.hint(t, state));
        let talk = Talk {
            hint,
            prompt: &self.prompt,
            marked: self.marked.within(&self.prompt),
            notice: self.notice.as_deref(),
            active: self.focus.is_none() && !self.playing,
            caret: self.caret_shown(),
            playing: self.playing,
            covered: (self.covered.get(), self.covered.target()),
            page: &self.page,
        };
        self.agent.draw(state, &talk, (&self.drawn, stale), c, fonts, &t)
    }

    /// What to say to someone who is being shown around, and what they can press.
    fn hint(&self, tour: Tour, state: &State) -> Option<(String, Vec<Offer>)> {
        let open = match &self.page {
            // It's there to be read.
            Page::About => return None,
            Page::View(name) => Some(name.as_str()),
            _ => None,
        };
        if let Some(demo) = self.demo.as_ref().filter(|_| tour == Tour::Ask && !self.welcomed) {
            return Some((demo.hello(), Demo::offers()));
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
        let size = self.wall.1;
        self.content.inset(-PAD).intersect(&Rect::new(0, TOP, size.w, size.h - TOP))
    }

    /// Where this part of the page was last drawn, as far as it can be seen.
    fn on_screen(&self, r: Rect) -> Rect {
        Rect { x: r.x + self.content.x, y: r.y + self.content.y - self.look.2, ..r }.intersect(&self.content)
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
            Page::History => self.history.page(state, widest.min(WIDEST)),
            page => built_in_page(page, state, self.demo.as_ref()),
        };
        // The past shows its own files and timers.
        let live = match self.history.state().filter(|_| self.page == Page::History) {
            Some(then) => Live(then, then.now),
            None => live,
        };
        let old = core::mem::replace(&mut self.tree, tree);
        let w = widest.min(self.tree.page());
        let before = (self.content, self.around_content());
        self.content = Rect::new((full.w - w) / 2, TOP, w, full.h - TOP);
        let mut scene = layout_scrolled(&self.tree, w, fonts, t, &live, &self.fields, self.focus.map(|i| (i, self.field_marked)), &self.scrolled);
        scene.show_caret(self.caret_shown(), t);
        let old_scene = core::mem::replace(&mut self.scene, scene);
        let changed = self.scene.changed(&old_scene);
        self.stale = self.stale.around(&if self.content != before.0 {
            before.1.around(&self.around_content())
        } else {
            self.on_screen(changed)
        });
        if self.scene_page != self.page {
            // Swapped at once, nobody would see what happened.
            self.arrived = Ease::rest(0);
            self.arrived.aim(256);
            self.touched.clear();
        }
        self.notice_changes(&old, state);
        self.scene_page = self.page.clone();
        self.keep_in_reach();
    }

    /// Paint the page and what is behind it. Nothing outside `r` changes.
    fn paint(&self, r: Rect, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let wall = |x: i32, y: i32, w: i32| &self.wall.2[(y * self.wall.1.w + x) as usize..][..w as usize];
        for y in r.y..r.y + r.h {
            c.copy(r.x, y, wall(r.x, y, r.w));
        }
        let (glow, touch, scroll, arrived) = self.look;
        if glow > 0 {
            c.glow(light(c.size), t.lamp, t.glow() * glow as u32 / 256);
        }
        let empty = if arrived < 256 { c.read(r) } else { Vec::new() };
        let lower = scroll - ARRIVE * (256 - arrived) / 256;
        self.scene.draw(c, fonts, self.content, lower);
        if touch > 0 {
            c.clipped(self.around_content(), |c| {
                self.scene.light_cards(c, (self.content.x, self.content.y - lower), &self.touched, touch as u32, t);
            });
        }
        if arrived < 256 {
            let page = c.read(r);
            for (i, (empty, page)) in empty.chunks(r.w.max(1) as usize).zip(page.chunks(r.w.max(1) as usize)).enumerate() {
                c.fade(r.x, r.y + i as i32, empty, page, arrived as u32);
            }
        }
        // What scrolls out at the top fades into the wallpaper.
        for i in 0..scroll.min(16) {
            let row = Rect::new(r.x, TOP + i, r.w, 1);
            let page = c.read(row);
            c.fade(r.x, row.y, wall(r.x, row.y, r.w), &page, i as u32 * 16);
        }
        for (x, color, text) in &self.line {
            c.text(fonts, Style::CAPTION, *x, 14, *color, text);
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

/// Where the agent's light falls into the room while it works.
fn light(full: Rect) -> Rect {
    let (w, h) = (full.w * 9 / 10, full.h * 9 / 10);
    Rect::new((full.w - w) / 2, full.h - h / 2, w, h)
}

/// Where a piece of text starts, its colour, and what it says.
type Word = (i32, u32, String);

/// One quiet line at the top: what the machine itself is doing.
fn status_line(state: &State, now: u64, status: Status, w: i32, fonts: &mut Fonts, t: &Theme) -> Vec<Word> {
    let secs = now / 1000 % 86400;
    let clock = format!("{:02}:{:02} UTC", secs / 3600, secs / 60 % 60);
    let mut line = Vec::new();
    let mut x = PAD;
    let mut item = |color: u32, text: &str| {
        let next = x + fonts.width(Style::CAPTION, text) + 24;
        // A phone has no room for all of them, and the first ones matter most.
        if next - 24 <= w - PAD {
            line.push((x, color, text.into()));
        }
        x = next;
    };
    match &state.network {
        Some(_) => item(t.muted, "Online"),
        None => item(t.warn, "No network"),
    }
    if !status.durable {
        item(t.bad, "Nothing is being saved");
    }
    let held = |e: &&Effect| matches!(e.state, EffectState::Waiting { .. }) && e.kind.needs_network();
    let held = state.effects.values().filter(held).count();
    if held > 0 && state.network.is_none() {
        item(t.warn, &format!("{held} waiting for the network"));
    }
    let unsure = state.effects.values().filter(|e| e.state == EffectState::Unknown).count();
    if unsure > 0 {
        item(t.warn, &format!("{unsure} to settle on Home"));
    }
    // The time matters least.
    let at = w - PAD - fonts.width(Style::CAPTION, &clock);
    if x <= at {
        line.push((at, t.text, clock));
    }
    line
}

fn text(s: impl Into<String>, tone: Tone) -> Node {
    Node::text(s, tone)
}
fn button(label: impl Into<String>, action: Value) -> Node {
    Node::Button { label: label.into(), primary: false, action }
}
fn card(title: &str, children: Vec<Node>) -> Node {
    Node::Card { title: title.into(), children }
}
fn stat(label: &str, value: String, detail: &str) -> Node {
    Node::Stat { label: label.into(), value, detail: detail.into(), tone: Tone::Normal }
}

/// What a new machine suggests to make: a title, what it is, and how to ask for it.
const IDEAS: [(&str, &str, &str); 3] = [
    ("Grocery list", "Tick things off as you shop.", "Make a grocery list I can tick off, with milk, eggs and bread"),
    ("Habits", "Small things to do every day.", "Make a habit tracker I can tick off, with reading and a walk"),
    ("Your day", "A plan, and a timer to focus.", "Plan my day"),
];

/// Our own pages use the same components as generated ones.
fn built_in_page(page: &Page, s: &State, demo: Option<&Demo>) -> Node {
    let mut children = Vec::new();
    match page {
        Page::About => children.extend(demo.into_iter().flat_map(Demo::page)),
        Page::Files => {
            children.push(Node::Heading { text: "Files".into() });
            if s.files.len() > FILES_LISTED {
                let note = format!("The {FILES_LISTED} that changed last, of {}. Ask for others, or type /show name.", s.files.len());
                children.push(text(note, Tone::Muted));
            }
            children.push(card("", vec![Node::Files]));
        }
        Page::Help => {
            children.push(Node::Heading { text: "Help".into() });
            let cmd = |t: &str, d: &str| fos_ui::Item {
                title: t.into(),
                detail: d.into(),
                badge: String::new(),
                tone: Tone::Normal,
            };
            children.push(card(
                "Commands that work without a model",
                vec![Node::List {
                    items: vec![
                        cmd("/write name text", "Save a file"),
                        cmd("/show name", "Read a file"),
                        cmd("/mv name newname", "Rename a file"),
                        cmd("/rm name", "Delete a file"),
                        cmd("/undo", "Undo what the agent changed in its last request"),
                        cmd("/back seconds", "Put everything back as it was that long ago"),
                        cmd("/erase name", "Delete a file and remove its content from history too"),
                        cmd("/get address [name]", "Download a web page into a file and show it"),
                        cmd("/timer seconds label", "Start a timer"),
                        cmd("/open view", "Open a saved view"),
                        cmd("/install name", "Add an app that comes with the system"),
                        cmd("/send person text", "Send a message"),
                        cmd("/tour", "Be shown around again"),
                        cmd("/theme dark or /theme light", "Change the theme"),
                        cmd("/stop", "Stop what the agent is doing"),
                        cmd("/reboot and /off", "Restart or shut down"),
                    ],
                }],
            ));
            children.push(card(
                "Keys",
                vec![Node::List {
                    items: vec![
                        cmd("Super", "Talk to the agent. Press it again for the whole conversation"),
                        cmd("The name of a screen", "Type it and press Enter to go there"),
                        cmd("F1 to F4", "Home, Files, History, Help"),
                        cmd("Left and Right, in History", "Go back and forward in time"),
                        cmd("Tab and Shift+Tab", "Move between controls. Esc returns to the prompt"),
                        cmd("Up, Down, Page Up, Page Down", "Scroll"),
                        cmd("Left, Right, Home, End", "Move in what you type. With Shift they select, and with Ctrl they go by word"),
                        cmd("Ctrl+A, C, X and V", "Select all, copy, cut and paste"),
                    ],
                }],
            ));
        }
        Page::Show(path) => {
            children.push(Node::Heading { text: path.clone() });
            let coming = |e: &Effect| matches!(&e.kind, EffectKind::Web(w) if w.save.as_ref() == Some(path));
            children.push(if s.files.contains_key(path) {
                card("", vec![Node::File { path: path.clone() }])
            } else if s.effects.values().any(coming) {
                text(if s.network.is_some() { "Loading…" } else { "Waiting for the network…" }, Tone::Muted)
            } else {
                text("There's no file with this name.", Tone::Muted)
            });
        }
        Page::Home | Page::History | Page::View(_) => {
            for (id, e) in &s.effects {
                if e.state != EffectState::Unknown {
                    continue;
                }
                let (title, body) = match &e.kind {
                    EffectKind::Send { to, body } => (format!("Was this message to {to} sent?"), body),
                    EffectKind::Web(w) => (format!("Did {} go through?", w.describe()), &w.body),
                    _ => continue,
                };
                let shown = body.chars().take(500).collect::<String>();
                children.push(card(
                    &title,
                    vec![
                        text(shown, Tone::Normal),
                        text("It was interrupted partway, so I can't tell.", Tone::Muted),
                        Node::Row {
                            children: vec![
                                button("Send it again", json!({"do": "effect.resolve", "id": id, "again": true})),
                                button("Leave it", json!({"do": "effect.resolve", "id": id, "again": false})),
                            ],
                        },
                    ],
                ));
            }
            let views: Vec<Node> =
                s.views.keys().map(|v| button(v.clone(), json!({"do": "view.open", "name": v}))).collect();
            let new = views.is_empty();
            children.push(Node::Heading { text: if new { "What should we make first?" } else { "Home" }.into() });
            if !new {
                children.push(card("Your screens", vec![Node::Row { children: views }]));
            }
            if new || s.tour == Some(Tour::Ask) {
                let idea = |(title, what, ask): (&str, &str, &str)| card(title, vec![text(what, Tone::Muted), button("Try this", json!({"suggest": ask}))]);
                children.push(Node::Row { children: IDEAS.map(idea).into() });
            }
            if !s.timers.is_empty() {
                children.push(card("Timers", vec![Node::Timers]));
            }
            if !new {
                children.push(Node::Row {
                    children: vec![
                        stat("Events recorded", s.events.to_string(), "Since this system was created"),
                        stat("Starts", s.boots.to_string(), "Everything here survived them"),
                        stat("Files", s.files.len().to_string(), "Kept in the event log"),
                    ],
                });
            }
            children.extend(demo.map(Demo::card));
        }
    }
    Node::Column { children }
}
