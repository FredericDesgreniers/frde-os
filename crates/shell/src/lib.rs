//! The screen: turns keys and clicks into commands, and state into pixels.
//! It holds only what is fine to lose in a restart, such as half-typed text.
//!
//! Generated views are clipped to the content area, so the top bar and the
//! conversation always show what is really going on.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod apps;
mod history;

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use apps::Shown;
use fos_harness::{Chat, Command, Effect, EffectKind, EffectState, Live, When, Runtime, State, Web, FILES_LISTED};
use fos_log::BlockDevice;
use fos_ui::{fill_action, layout, wrap, Canvas, Fonts, Node, Rect, Scene, Style, Target, Theme, Tone};
use history::{History, Look};
use serde_json::{json, Value};

const BAR: i32 = 44;
const SIDE: i32 = 380;
const TABS: i32 = 48;
const PAD: i32 = 24;
/// Time in which a scroll covers about two thirds of what is left.
const GLIDE_MS: i64 = 45;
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
    /// Where the page is scrolled to, and where it is on its way there, in 1/256 pixel.
    scroll: i32,
    glide: i64,
    max_scroll: i32,
    seen_open: u64,
    notice: Option<String>,
    tabs: Vec<(Rect, Page)>,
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
            scroll: 0,
            glide: 0,
            max_scroll: 0,
            seen_open: state.opened_at,
            notice: None,
            tabs: Vec::new(),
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
    pub fn recall<D: BlockDevice>(&mut self, rt: &mut Runtime<D>) -> bool {
        self.history.recall(rt)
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
        self.scroll = 0;
        self.glide = 0;
    }

    /// Follow changes in state, such as an agent opening a view.
    fn sync(&mut self, state: &State) {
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
        let app = self.app.as_ref().filter(|a| a.wants_keys() && self.focus.is_none())?;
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
            Key::Esc => {
                self.focus = None;
                self.playing = false;
                self.notice = None;
            }
            Key::Tab | Key::BackTab => {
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
            Key::Left if self.page == Page::History => self.history.see(Look::Earlier),
            Key::Right if self.page == Page::History => self.history.see(Look::Later),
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
                self.notice = None;
                self.typed(text.trim(), state)
            }
        }
    }

    /// Lines starting with `/` run commands directly, so everything still works
    /// without a model.
    fn typed(&mut self, text: &str, state: &State) -> Option<Intent> {
        let Some(line) = text.strip_prefix('/') else {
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
        if let Some((_, page)) = self.tabs.iter().find(|(r, _)| r.contains(x, y)).cloned() {
            return self.go(page);
        }
        if self.content.contains(x, y) {
            let (px, py) = (x - self.content.x, y - self.content.y + self.offset());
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

    /// Move `ms` milliseconds closer to where the page should be. True until it's there.
    pub fn glide(&mut self, ms: u64) -> bool {
        let left = ((self.scroll as i64) << 8) - self.glide;
        let ms = ms.min(100) as i64;
        // The last bit moves at a steady pace, so that it doesn't creep.
        let step = (left.abs() / (ms + GLIDE_MS) * ms).max(ms * 24).min(left.abs());
        self.glide += step * left.signum();
        left != 0
    }

    fn offset(&self) -> i32 {
        ((self.glide + 128) >> 8) as i32
    }

    /// The mouse wheel turned, by this many pixels.
    pub fn wheel(&mut self, d: i32) {
        self.scroll_by(d);
    }

    fn scroll_by(&mut self, d: i32) {
        self.scroll = (self.scroll + d).clamp(0, self.max_scroll);
    }

    fn reveal_focus(&mut self) {
        if let Some(h) = self.focus.and_then(|i| self.scene.hits.get(i)) {
            if h.rect.y < self.scroll {
                self.scroll = (h.rect.y - 12).max(0);
            } else if h.rect.y + h.rect.h > self.scroll + self.content.h {
                self.scroll = h.rect.y + h.rect.h + 12 - self.content.h;
            }
        }
    }

    pub fn draw(&mut self, state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts) {
        self.sync(state);
        let t = Theme::named(&state.theme);
        let full = c.size;
        c.fill(full, t.bg);
        self.draw_side(state, c, fonts, &t);

        let main = Rect::new(SIDE, BAR, full.w - SIDE, full.h - BAR);
        self.draw_tabs(state, c, fonts, &t, main);
        self.content = Rect::new(main.x + PAD, main.y + TABS + 12, main.w - 2 * PAD, main.h - TABS - 12);
        let live = Live(state, now);
        self.tree = match &self.page {
            Page::View(name) => match (&self.app, state.views.get(name)) {
                (Some(app), Some(v)) => app.tree(v, &live),
                (None, Some(v)) => v.tree.clone(),
                _ => return,
            },
            Page::History => self.history.page(state, self.content.w),
            page => built_in_page(page, state),
        };
        // The past shows its own files and timers.
        let live = match self.history.state().filter(|_| self.page == Page::History) {
            Some(then) => Live(then, then.now),
            None => live,
        };
        self.scene = layout(&self.tree, self.content.w, fonts, &t, &live, &self.fields, self.focus);
        self.scene_page = self.page.clone();
        self.max_scroll = (self.scene.height + PAD - self.content.h).max(0);
        self.scroll = self.scroll.min(self.max_scroll);
        self.glide = self.glide.clamp(0, (self.max_scroll as i64) << 8);
        self.scene.draw(c, fonts, self.content, self.offset());

        self.draw_bar(state, now, status, c, fonts, &t);
    }

    fn draw_bar(&self, state: &State, now: u64, status: Status, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let w = c.size.w;
        c.fill(Rect::new(0, 0, w, BAR), t.surface);
        c.fill(Rect::new(0, BAR - 1, w, 1), t.border);
        c.text(fonts, Style::STRONG, 20, 11, t.text, "frde_os");
        let secs = now / 1000 % 86400;
        let clock = format!("{:02}:{:02} UTC", secs / 3600, secs / 60 % 60);
        let mut x = w - 20;
        let mut item = |color: u32, text: &str| {
            x -= fonts.width(Style::CAPTION, text);
            c.text(fonts, Style::CAPTION, x, 13, color, text);
            x -= 24;
        };
        item(t.text, &clock);
        match &state.network {
            Some(address) => item(t.good, &format!("Online, {address}")),
            None => item(t.warn, "No network"),
        }
        if !status.durable {
            item(t.bad, "Nothing is being saved");
        }
        if !state.turns.is_empty() {
            item(t.accent, "Working…");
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

    fn draw_side(&self, state: &State, c: &mut Canvas, fonts: &mut Fonts, t: &Theme) {
        let h = c.size.h;
        c.fill(Rect::new(SIDE - 1, BAR, 1, h - BAR), t.border);
        let (x, w) = (20, SIDE - 41);

        // Prompt, growing upwards as it wraps.
        let mut lines = wrap(fonts, Style::BODY, &self.prompt, w - 28);
        // `wrap` trims trailing spaces, but the caret should still follow them.
        let spaces = self.prompt.len() - self.prompt.trim_end_matches(' ').len();
        if let Some(l) = lines.last_mut() {
            l.extend(core::iter::repeat_n(' ', spaces.min(20)));
        }
        let shown = &lines[lines.len().saturating_sub(6)..];
        let line_h = Style::BODY.line_height();
        let box_h = shown.len() as i32 * line_h + 20;
        let input = Rect::new(x, h - box_h - 20, w, box_h);
        let active = self.focus.is_none() && !self.playing;
        c.panel(input, 8, if active { t.accent } else { t.muted }, t.surface);
        for (i, l) in shown.iter().enumerate() {
            let ly = input.y + 10 + i as i32 * line_h;
            let lw = c.text(fonts, Style::BODY, x + 14, ly, t.text, l);
            if active && i + 1 == shown.len() {
                c.fill(Rect::new(x + 15 + lw, ly + 1, 2, 18), t.accent);
            }
        }
        if self.prompt.is_empty() {
            let hint = if self.playing { "Press Esc to type here" } else { "Ask, or type /help" };
            c.text(fonts, Style::BODY, x + 20, input.y + 10, t.muted, hint);
        }

        let mut y = input.y - 12;
        if let Some(n) = &self.notice {
            for l in wrap(fonts, Style::CAPTION, n, w).iter().rev() {
                y -= Style::CAPTION.line_height();
                c.text(fonts, Style::CAPTION, x, y, t.warn, l);
            }
            y -= 12;
        }

        // Conversation, newest at the bottom.
        c.clipped(Rect::new(0, BAR, SIDE - 1, y - BAR), |c| {
            for item in state.chat.iter().rev() {
                if y < BAR {
                    break;
                }
                let (name, color) = match item.from {
                    Chat::User => ("You", t.accent),
                    Chat::Agent => ("Agent", t.text),
                    Chat::System => ("System", t.good),
                    Chat::Error => ("Problem", t.bad),
                };
                for l in wrap(fonts, Style::BODY, &item.text, w).iter().rev() {
                    y -= line_h;
                    c.text(fonts, Style::BODY, x, y, t.text, l);
                }
                y -= Style::CAPTION.line_height() + 2;
                c.text(fonts, Style { size: 13, ..Style::STRONG }, x, y, color, name);
                y -= 16;
            }
        });
    }

    fn draw_tabs(&mut self, state: &State, c: &mut Canvas, fonts: &mut Fonts, t: &Theme, main: Rect) {
        let mut pages = vec![Page::Home, Page::Files, Page::History];
        if self.page == Page::Help {
            pages.push(Page::Help);
        }
        if let Page::Show(_) = self.page {
            pages.push(self.page.clone());
        }
        pages.extend(state.views.keys().map(|v| Page::View(v.clone())));
        self.tabs.clear();
        let mut x = main.x + PAD;
        for p in pages {
            let on = p == self.page;
            let name: String = match &p {
                Page::Home => "Home".into(),
                Page::Files => "Files".into(),
                Page::History => "History".into(),
                Page::Help => "Help".into(),
                Page::Show(v) | Page::View(v) => v.chars().take(24).collect(),
            };
            let style = if on { Style::STRONG } else { Style::BODY };
            let w = fonts.width(style, &name);
            if x + w > main.x + main.w - PAD {
                break;
            }
            c.text(fonts, style, x, main.y + 14, if on { t.text } else { t.muted }, &name);
            if on {
                c.fill(Rect::new(x, main.y + TABS - 3, w, 2), t.accent);
            }
            self.tabs.push((Rect::new(x - 10, main.y, w + 20, TABS), p));
            x += w + 28;
        }
        c.fill(Rect::new(main.x, main.y + TABS - 1, main.w, 1), t.border);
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
