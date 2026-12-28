//! What one tab shows and hears: the shell with its picture. The same whether
//! the machine is here or in another tab, because it only needs the state.
use crate::{key, sites, Event};
use fos_harness::State;
use fos_shell::{GOOGLE, Demo, Intent, Read, Shell, Status};
use fos_ui::{Canvas, Fonts, Rect};
use serde::Deserialize;

/// Sizes of screen we draw, also in `page/index.html`. A larger window sees it stretched, and blurred.
const WIDTHS: (i32, i32) = (320, 5120);
const HEIGHTS: (i32, i32) = (320, 2880);
/// The most pixels that are drawn sharper than the page needs, so that everything still moves evenly.
const SHARPEST: i32 = 9_000_000;
/// The page hears no more often what is on the screen, because putting that together takes time.
const WORDS_MS: u64 = 250;

/// The model that the website's server asks.
#[derive(Deserialize)]
struct Model {
    name: String,
    maker: String,
    id: String,
}

pub struct Surface {
    pub shell: Shell,
    fonts: Fonts,
    pub size: (i32, i32),
    /// How many pixels to a unit the display has.
    sharp: i32,
    /// What the page says that a keyboard covers.
    covered: i32,
    frame: Vec<u32>,
    dirty: bool,
    seen: (u64, u64),
    said: Option<String>,
    glided: u64,
    drawn_second: u64,
    /// Where the page knows that texts are.
    pub texts: Vec<Rect>,
    pub caret: Rect,
    /// Whether the page is at its top, and at its end.
    pub ends: (bool, bool),
    /// What it last heard of the screen in words, when, and whether that may have changed since.
    pub words: Vec<Read>,
    worded: u64,
    unread: bool,
    /// How many steps back it knows of.
    depth: usize,
    /// Whether the page can connect a Google account.
    pub can_connect: bool,
    asked: bool,
}

fn shell(screen: u64, state: &State) -> Shell {
    let Model { name, maker, id } = serde_json::from_str(include_str!("../page/model.json")).expect("model.json is a model");
    Shell::on(screen, state).demo(Demo { model: name, maker, id, credits: sites::credits() })
}

impl Surface {
    pub fn new(screen: u64, state: &State) -> Self {
        let shell = shell(screen, state);
        Surface { shell, texts: vec![], caret: Rect::default(), ends: (true, true), words: vec![], worded: 0, unread: false, depth: 0, can_connect: false, asked: false, fonts: Fonts::new(), size: (1280, 800), sharp: 1, covered: 0, frame: vec![], dirty: true, seen: (0, 0), said: None, glided: 0, drawn_second: 0 }
    }

    /// Begin with this screen, as nobody has seen it here yet.
    pub fn restart(&mut self, screen: u64, state: &State) {
        self.shell = shell(screen, state).instead_of(&self.shell);
        self.dirty = true;
    }

    /// Go on with this screen of a machine that may be another one than before.
    pub fn move_to(&mut self, screen: u64) {
        self.shell.move_to(screen);
        self.dirty = true;
    }

    pub fn notify(&mut self, text: String) {
        self.shell.notify(text);
        self.dirty = true;
    }

    /// Whether to ask for the Google account, because something waits for it. Without a network it couldn't be connected.
    pub fn asks(&self, state: &State, connected: bool) -> bool {
        self.can_connect && !connected && state.network.is_some() && state.wants(GOOGLE).next().is_some()
    }

    /// Someone tried to connect Google. The page may say that it worked, but only proof counts.
    pub fn connected(&mut self, proven: bool) {
        if proven {
            // What waited for it goes on, and says more than we could.
            self.shell.quiet();
            self.dirty = true;
        } else {
            self.notify("Not connected. Google has to allow both calendar and mail.".into());
        }
    }

    /// Where the texts are that can be typed in, if that, the caret or where the page is changed.
    pub fn take_texts(&mut self) -> Option<Vec<Rect>> {
        let (texts, caret) = (self.shell.texts(), self.shell.caret());
        let ends = self.shell.ends();
        let moved = (core::mem::replace(&mut self.caret, caret) != caret) | (core::mem::replace(&mut self.ends, ends) != ends);
        (moved || texts != self.texts).then(|| self.texts.clone_from(&texts)).map(|_| texts)
    }

    /// The screen in words, and how many steps back there are, if those changed.
    pub fn take_words(&mut self, up: u64) -> (Option<Vec<Read>>, Option<usize>) {
        let depth = self.shell.depth();
        let deeper = (core::mem::replace(&mut self.depth, depth) != depth).then_some(depth);
        if !self.unread || up < self.worded.saturating_add(WORDS_MS) {
            return (None, deeper);
        }
        (self.unread, self.worded) = (false, up);
        let words = self.shell.read();
        ((words != self.words).then(|| self.words.clone_from(&words)).map(|_| words), deeper)
    }

    /// How many pixels to a unit we draw.
    fn scale(&self) -> i32 {
        let (w, h) = self.size;
        (1..=self.sharp).rev().find(|n| w * h * n * n <= SHARPEST).unwrap_or(1)
    }

    pub fn frame(&self) -> (&[u32], i32) {
        (&self.frame, self.size.0 * self.scale())
    }

    /// Take what the person did. Everything else that happens isn't for here.
    pub fn input(&mut self, event: Event, state: &State) -> Option<Intent> {
        // The shell finds out by itself what a pointer changes.
        self.dirty |= !matches!(event, Event::Hover(..));
        let (w, h) = self.size;
        let on_screen = |x: i32, y: i32| (x.clamp(0, w - 1), y.clamp(0, h - 1));
        match event {
            Event::Key(name) => return key(&name).and_then(|k| self.shell.key(k, state)),
            Event::Click(x, y) => {
                let (x, y) = on_screen(x, y);
                return self.shell.click(x, y, state);
            }
            Event::Down(x, y) => {
                let (x, y) = on_screen(x, y);
                return self.shell.down(x, y, state);
            }
            Event::Up(x, y) => return self.shell.up(x, y, state),
            Event::Touch(x, y) => self.shell.finger((x >= 0 && y >= 0 && x < w && y < h).then_some((x, y))),
            Event::Back => return self.shell.back(),
            Event::Stand(n, said) => {
                self.shell.stand(n, &said, state);
                // They came from somewhere else, so where the next key leads is news to them, even if we were there.
                (self.words, self.unread) = (vec![], true);
            }
            Event::Choose(n, said) => return self.shell.choose(n, &said, state),
            Event::Drag(x, y) => {
                let (x, y) = on_screen(x, y);
                self.shell.drag(x, y);
            }
            Event::Pan(x, y, dx, dy) => {
                let (x, y) = on_screen(x, y);
                self.shell.pan(x, y, dx, dy);
            }
            Event::CanConnect => self.can_connect = true,
            Event::Size(w, h) => self.size = (w.clamp(WIDTHS.0, WIDTHS.1), h.clamp(HEIGHTS.0, HEIGHTS.1)),
            Event::Sharp(n) => self.sharp = n.clamp(1, 3),
            Event::Hover(x, y) => self.shell.hover((x >= 0 && y >= 0 && x < w && y < h).then_some((x, y))),
            Event::Calm(calm) => self.shell.calm(calm),
            Event::Covered(h) => self.covered = h,
            _ => {}
        }
        None
    }

    /// Draw what is new, and say which part of the picture that is, in pixels. `beat`
    /// changes when apps may look different though the state is the same, and
    /// comes with whether the shell found something to show in the past.
    pub fn draw(&mut self, state: &State, now: u64, up: u64, (beat, found): (u64, bool), status: Status) -> Option<Rect> {
        self.dirty |= found || (state.events, beat) != self.seen || status.saying != self.said.as_deref() || status.asks != self.asked;
        if self.dirty {
            (self.seen, self.said, self.asked) = ((state.events, beat), status.saying.map(String::from), status.asks);
        }
        // At least the smallest screen stays free. The page moves the picture up when that isn't enough.
        self.shell.cover(self.covered.clamp(0, self.size.1 - HEIGHTS.0));
        // The page calls this once for every picture that the display shows.
        let moved = self.shell.glide(up.saturating_sub(self.glided));
        self.glided = up;
        let ((w, h), n) = (self.size, self.scale());
        self.frame.resize((w * h * n * n) as usize, 0);
        let mut canvas = Canvas::sharp(&mut self.frame, w, h, (w * n) as usize, n);
        let drawn = if self.dirty || now / 1000 != self.drawn_second {
            (self.dirty, self.drawn_second) = (false, now / 1000);
            self.shell.draw(state, now, status, &mut canvas, &mut self.fonts)
        } else if moved {
            self.shell.draw_moved(state, &mut canvas, &mut self.fonts)
        } else {
            Rect::default()
        };
        self.unread |= !drawn.is_empty();
        if drawn.is_empty() {
            // Between pictures, because the first one shouldn't have to wait for this.
            self.fonts.warm(n);
        }
        (!drawn.is_empty()).then(|| drawn.times(n))
    }
}
