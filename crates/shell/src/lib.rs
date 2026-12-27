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
mod ease;
mod history;

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use agent::{Agent, Talk, Touch, FOOT};
use apps::Shown;
use ease::Ease;
use fos_harness::{Actor, Command, Effect, EffectKind, EffectState, Live, Past, State, Web, When, FILES_LISTED};
use fos_ui::{fill_action, layout, wallpaper, Blur, Canvas, Fonts, Node, Rect, Scene, Style, Target, Theme, Tone};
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
/// How the room lights up while the agent works.
const GLOW_MS: i64 = 220;
const MAX_FIELD: usize = 2000;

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
    /// The key that always reaches the agent.
    Agent,
}

/// What looks different after some time has passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Moved {
    Nothing,
    /// Only the agent, so `draw_agent` is enough.
    Agent,
    Everything,
}

/// What the user asked for, and whether it came through a view an agent wrote.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    User(Command),
    View { name: String, action: Value },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// False when running from memory because there's no usable disk.
    pub durable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Files,
    History,
    Help,
    /// One file's contents.
    Show(String),
    View(String),
}

pub struct Shell {
    prompt: String,
    page: Page,
    /// Index into the page's hits. `None` means the prompt has focus.
    focus: Option<usize>,
    fields: BTreeMap<String, String>,
    scroll: Ease,
    max_scroll: i32,
    seen_open: u64,
    notice: Option<String>,
    agent: Agent,
    /// How strongly the agent's light shines, up to 256.
    glow: Ease,
    /// The cards an agent just changed, and how much they still glow.
    touched: Vec<usize>,
    touch: Ease,
    /// When the code of the app that was last drawn was started.
    born: u64,
    /// The wallpaper, and the page drawn on it.
    wall: (String, Vec<u32>),
    drawn: Vec<u32>,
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
}

impl Shell {
    pub fn new(state: &State) -> Self {
        let page = state.open_view.clone().map_or(Page::Home, Page::View);
        Shell {
            prompt: String::new(),
            page: page.clone(),
            focus: None,
            fields: BTreeMap::new(),
            scroll: Ease::default(),
            max_scroll: 0,
            seen_open: state.opened_at,
            notice: None,
            agent: Agent::new(state),
            glow: Ease::default(),
            touched: Vec::new(),
            touch: Ease::default(),
            born: 0,
            wall: Default::default(),
            drawn: Vec::new(),
            scene: Scene::default(),
            scene_page: page,
            content: Rect::default(),
            app: None,
            playing: false,
            history: History::default(),
            tree: Node::Divider,
        }
    }

    pub fn notify(&mut self, text: String) {
        self.notice = Some(text);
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
        self.history.recall(all)
    }

    fn show(&mut self, page: Page) {
        if page == Page::History || self.page == Page::History {
            self.history.see(Look::Now);
        }
        if self.page != page {
            self.fields.clear();
        }
        self.page = page;
        self.focus = None;
        self.scroll = Ease::default();
    }

    /// Follow changes in state, such as an agent opening a view.
    fn sync(&mut self, state: &State) {
        self.agent.listen(state);
        if state.opened_at != self.seen_open {
            self.seen_open = state.opened_at;
            match &state.open_view {
                Some(v) => self.show(Page::View(v.clone())),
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
            return Some(Intent::User(Command::ViewOpen { name }));
        }
        self.show(page);
        None
    }

    /// Tell the system when the view it thinks is open has left the screen.
    pub fn left(&mut self, state: &State) -> Option<Command> {
        self.sync(state);
        let away = state.open_view.is_some() && !matches!(self.page, Page::View(_));
        away.then_some(Command::ViewClose {})
    }

    /// Give a key to the app, if it's for it.
    fn play(&mut self, key: Key) -> Option<Intent> {
        let app = self.app.as_ref().filter(|a| a.wants_keys() && self.focus.is_none() && !self.agent.is_open())?;
        let mut letter = [0; 4];
        let key = match key {
            Key::Up => "ArrowUp",
            Key::Down => "ArrowDown",
            Key::Left => "ArrowLeft",
            Key::Right => "ArrowRight",
            Key::Char(c) if self.playing => c.encode_utf8(&mut letter),
            Key::Enter if self.playing => "Enter",
            Key::Backspace if self.playing => "Backspace",
            _ => return None,
        };
        Some(Intent::User(Command::AppKey { name: app.name.clone(), key: key.to_string() }))
    }

    pub fn key(&mut self, key: Key, state: &State) -> Option<Intent> {
        self.sync(state);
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
                self.reveal_focus();
            }
            Key::Up => self.scroll_by(-60),
            Key::Down => self.scroll_by(60),
            Key::PageUp => self.scroll_by(-400),
            Key::PageDown => self.scroll_by(400),
            Key::F(1) => return self.go(Page::Home),
            Key::F(2) => return self.go(Page::Files),
            Key::F(3) => return self.go(Page::History),
            Key::F(4) => return self.go(Page::Help),
            Key::Left if self.page == Page::History && !self.agent.is_open() => self.history.see(Look::Earlier),
            Key::Right if self.page == Page::History && !self.agent.is_open() => self.history.see(Look::Later),
            Key::F(_) | Key::Left | Key::Right => {}
            Key::Char(c) => self.edit(|s| {
                if s.len() < MAX_FIELD {
                    s.push(c)
                }
            }),
            Key::Backspace => self.edit(|s| {
                s.pop();
            }),
            Key::Enter => return self.enter(state),
        }
        None
    }

    fn edit(&mut self, f: impl FnOnce(&mut String)) {
        let Some(i) = self.focus else { return f(&mut self.prompt) };
        if let Some(Target::Input { name }) = self.scene.hits.get(i).map(|h| &h.target) {
            f(self.fields.entry(name.clone()).or_default());
        }
    }

    fn enter(&mut self, state: &State) -> Option<Intent> {
        match self.focus {
            Some(i) => self.press(i, None, state),
            None => {
                let text = core::mem::take(&mut self.prompt);
                self.say(&text, state)
            }
        }
    }

    /// As if the user had typed this and pressed Enter. What they were typing stays.
    pub fn say(&mut self, text: &str, state: &State) -> Option<Intent> {
        self.notice = None;
        self.agent.hush();
        self.agent.scroll.aim(0);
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
            _ => None,
        })
    }

    /// The name of a page goes there. Lines starting with `/` run commands
    /// directly, so everything still works without a model.
    fn typed(&mut self, text: &str, state: &State) -> Option<Intent> {
        let Some(line) = text.strip_prefix('/') else {
            if let Some(page) = self.named(text, state) {
                return self.go(page);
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
            "open" if !rest.is_empty() => Some(Command::ViewOpen { name: rest.into() }),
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
                Some((x * scale.0 / scale.1, y * scale.0 / scale.1))
            }
            _ => None,
        };
        match &hit.target {
            Target::Input { .. } => {
                self.focus = Some(i);
                None
            }
            Target::Button { action } | Target::Canvas { action, .. } => {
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
        match self.agent.click(x, y) {
            Touch::Page(page) => return self.go(page),
            Touch::Pill => {
                let open = self.agent.is_open();
                // While a game has the keys, the first click only takes them back.
                if !open && !self.playing || open && self.agent.on_button(x, y) {
                    self.agent.set_open(!open);
                }
                self.focus = None;
                self.playing = false;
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
            let Some(i) = self.scene.hits.iter().position(|h| h.rect.contains(px, py)) else {
                self.playing = self.app.as_ref().is_some_and(|a| a.wants_keys());
                self.focus = self.focus.filter(|_| !self.playing);
                return None;
            };
            let r = self.scene.hits[i].rect;
            return self.press(i, Some((px - r.x, py - r.y)), state);
        }
        self.focus = None;
        self.playing = false;
        None
    }

    /// Let `ms` milliseconds pass for everything that moves.
    pub fn glide(&mut self, ms: u64) -> Moved {
        let agent = self.agent.step(ms, self.playing);
        let page = self.scroll.step(ms, GLIDE_MS) | self.glow.step(ms, GLOW_MS) | self.touch.step(ms, TOUCH_MS);
        match (page, agent) {
            (true, _) => Moved::Everything,
            (_, true) => Moved::Agent,
            _ => Moved::Nothing,
        }
    }

    /// The mouse wheel turned, by this many pixels.
    pub fn wheel(&mut self, d: i32) {
        self.scroll_by(d);
    }

    fn scroll_by(&mut self, d: i32) {
        if self.agent.is_open() {
            let to = self.agent.scroll.target() - d;
            self.agent.scroll.aim(to.max(0));
        } else {
            self.scroll.aim((self.scroll.target() + d).clamp(0, self.max_scroll));
        }
    }

    fn reveal_focus(&mut self) {
        if let Some(h) = self.focus.and_then(|i| self.scene.hits.get(i)) {
            let (at, room) = (self.scroll.target(), self.content.h - FOOT);
            if h.rect.y < at {
                self.scroll.aim((h.rect.y - 12).max(0));
            } else if h.rect.y + h.rect.h > at + room {
                self.scroll.aim(h.rect.y + h.rect.h + 12 - room);
            }
        }
    }

    /// Draw everything.
    pub fn draw(&mut self, state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts) {
        self.sync(state);
        let t = Theme::named(&state.theme);
        let full = c.size;
        if self.wall.0 != state.theme || self.wall.1.len() != (full.w * full.h) as usize {
            self.wall = (state.theme.clone(), wallpaper(&t, full.w, full.h));
        }
        let mut drawn = core::mem::take(&mut self.drawn);
        drawn.clear();
        drawn.extend_from_slice(&self.wall.1);
        let mut page = Canvas::new(&mut drawn, full.w, full.h, full.w as usize);
        self.draw_page(state, now, status, &mut page, fonts, &t);
        let far = self.agent.is_open() || self.agent.opened.get() > 0;
        self.agent.far = far.then(|| Blur::of(&page, full, 2).tint(t.bg, 80));
        self.drawn = drawn;
        self.agent.everywhere();
        self.draw_agent(state, c, fonts);
    }

    /// Draw only the agent again, over the page as it was. Returns the part of
    /// the screen that may have changed.
    pub fn draw_agent(&mut self, state: &State, c: &mut Canvas, fonts: &mut Fonts) -> Rect {
        let t = Theme::named(&state.theme);
        let talk = Talk {
            prompt: &self.prompt,
            notice: self.notice.as_deref(),
            active: self.focus.is_none() && !self.playing,
            playing: self.playing,
            page: &self.page,
        };
        self.agent.draw(state, &talk, &self.drawn, c, fonts, &t)
    }

    fn draw_page(&mut self, state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let full = c.size;
        let working = !state.turns.is_empty() && state.network.is_some();
        self.glow.aim(if working { 256 } else { 0 });
        if self.glow.get() > 0 {
            let (w, h) = (full.w * 9 / 10, full.h * 9 / 10);
            c.glow(Rect::new((full.w - w) / 2, full.h - h / 2, w, h), t.lamp, t.glow() * self.glow.get() as u32 / 256);
        }

        let widest = (full.w - 2 * PAD).min(WIDEST);
        let live = Live(state, now);
        let tree = match &self.page {
            Page::View(name) => match (&self.app, state.views.get(name)) {
                (Some(app), Some(v)) => app.tree(v, &live),
                (None, Some(v)) => v.tree.clone(),
                _ => return,
            },
            Page::History => self.history.page(state, widest),
            page => built_in_page(page, state),
        };
        // The past shows its own files and timers.
        let live = match self.history.state().filter(|_| self.page == Page::History) {
            Some(then) => Live(then, then.now),
            None => live,
        };
        let old = core::mem::replace(&mut self.tree, tree);
        let w = widest.min(self.tree.snug().unwrap_or(widest));
        self.content = Rect::new((full.w - w) / 2, TOP, w, full.h - TOP);
        self.scene = layout(&self.tree, w, fonts, t, &live, &self.fields, self.focus);
        self.notice_changes(&old, state);
        self.scene_page = self.page.clone();
        self.max_scroll = (self.scene.height + FOOT - self.content.h).max(0);
        self.scroll.clamp(0, self.max_scroll);
        self.scene.draw(c, fonts, self.content, self.scroll.get());
        if self.touch.get() > 0 {
            self.draw_touched(c, t);
        }

        // What scrolls out at the top fades into the wallpaper.
        for i in 0..self.scroll.get().min(16) {
            let y = TOP + i;
            let row = Rect::new(0, y, full.w, 1);
            let page = c.read(row);
            c.fade(0, y, &self.wall.1[(y * full.w) as usize..][..full.w as usize], &page, i as u32 * 16);
        }
        draw_status(state, now, status, c, fonts, t);
    }

    /// See which cards an agent has just changed.
    fn notice_changes(&mut self, old: &Node, state: &State) {
        let Page::View(name) = &self.page else { return };
        let Some(view) = state.views.get(name) else { return };
        // What an app shows changes all the time, so there only new code counts.
        let changed = if view.is_app() { self.born != view.born } else { self.tree != *old };
        self.born = view.born;
        if !changed || self.scene_page != self.page || !matches!(view.by, Actor::Agent { .. }) {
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
        }
    }

    fn draw_touched(&self, c: &mut Canvas, t: &Theme) {
        let light = self.touch.get().min(256) as u32;
        let area = self.content.inset(-PAD).intersect(&Rect::new(0, TOP, c.size.w, c.size.h));
        c.clipped(area, |c| {
            self.scene.light_cards(c, (self.content.x, self.content.y - self.scroll.get()), &self.touched, light, t);
        });
    }
}

/// One quiet line at the top: what the machine itself is doing.
fn draw_status(state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
    let secs = now / 1000 % 86400;
    let clock = format!("{:02}:{:02} UTC", secs / 3600, secs / 60 % 60);
    let w = fonts.width(Style::CAPTION, &clock);
    c.text(fonts, Style::CAPTION, c.size.w - PAD - w, 14, t.text, &clock);
    let mut x = PAD;
    let mut item = |color: u32, text: &str| x += c.text(fonts, Style::CAPTION, x, 14, color, text) + 24;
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
}

fn text(s: impl Into<String>, tone: Tone) -> Node {
    Node::Text { text: s.into(), tone, mono: false }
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

/// Our own pages use the same components as generated ones.
fn built_in_page(page: &Page, s: &State) -> Node {
    let mut children = Vec::new();
    match page {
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
                        cmd("/install Calendar or /install Mail", "Add an app that comes with the system"),
                        cmd("/send person text", "Send a message"),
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
                        cmd("Arrows, Page Up, Page Down", "Scroll"),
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
            children.push(Node::Heading { text: "Home".into() });
            children.push(Node::Row {
                children: vec![
                    stat("Events recorded", s.events.to_string(), "Since this system was created"),
                    stat("Starts", s.boots.to_string(), "Everything here survived them"),
                    stat("Files", s.files.len().to_string(), "Kept in the event log"),
                ],
            });
            children.push(card("Timers", vec![Node::Timers]));
            let views: Vec<Node> =
                s.views.keys().map(|v| button(v.clone(), json!({"do": "view.open", "name": v}))).collect();
            let views = if views.is_empty() {
                text("None yet. Ask for one, for example \"plan my day\".", Tone::Muted)
            } else {
                Node::Row { children: views }
            };
            children.push(card("Saved views", vec![views]));
        }
    }
    Node::Column { children }
}
