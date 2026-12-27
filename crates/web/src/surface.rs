//! What one tab shows and hears: the shell with its picture. The same whether
//! the machine is here or in another tab, because it only needs the state.
use crate::{key, Event};
use fos_harness::State;
use fos_shell::{Intent, Shell, Status};
use fos_ui::{Canvas, Fonts, Rect};

/// Sizes of screen we draw, also in `page/index.html`. A larger window sees it stretched, and blurred.
const WIDTHS: (i32, i32) = (320, 5120);
const HEIGHTS: (i32, i32) = (320, 2880);

pub struct Surface {
    pub shell: Shell,
    fonts: Fonts,
    pub size: (i32, i32),
    frame: Vec<u32>,
    dirty: bool,
    seen: (u64, u64),
    said: Option<String>,
    glided: u64,
    drawn_second: u64,
}

impl Surface {
    pub fn new(screen: u64, state: &State) -> Self {
        let shell = Shell::on(screen, state);
        Surface { shell, fonts: Fonts::new(), size: (1280, 800), frame: vec![], dirty: true, seen: (0, 0), said: None, glided: 0, drawn_second: 0 }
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

    pub fn frame(&self) -> (&[u32], i32) {
        (&self.frame, self.size.0)
    }

    /// Take what the person did. Everything else that happens isn't for here.
    pub fn input(&mut self, event: Event, state: &State) -> Option<Intent> {
        self.dirty = true;
        let (w, h) = self.size;
        let on_screen = |x: i32, y: i32| (x.clamp(0, w - 1), y.clamp(0, h - 1));
        match event {
            Event::Key(name) => return key(&name).and_then(|k| self.shell.key(k, state)),
            Event::Click(x, y) => {
                let (x, y) = on_screen(x, y);
                return self.shell.click(x, y, state);
            }
            Event::Drag(x, y) => {
                let (x, y) = on_screen(x, y);
                self.shell.drag(x, y);
            }
            Event::Wheel(d) => self.shell.wheel(d),
            Event::Ask(text) => return self.shell.say(&text, state),
            Event::Size(w, h) => self.size = (w.clamp(WIDTHS.0, WIDTHS.1), h.clamp(HEIGHTS.0, HEIGHTS.1)),
            _ => {}
        }
        None
    }

    /// Draw what is new, and say which part of the picture that is. `beat`
    /// changes when apps may look different though the state is the same, and
    /// comes with whether the shell found something to show in the past.
    pub fn draw(&mut self, state: &State, now: u64, up: u64, (beat, found): (u64, bool), status: Status) -> Option<Rect> {
        self.dirty |= found || (state.events, beat) != self.seen || status.saying != self.said.as_deref();
        if self.dirty {
            (self.seen, self.said) = ((state.events, beat), status.saying.map(String::from));
        }
        // The page calls this once for every picture that the display shows.
        let moved = self.shell.glide(up.saturating_sub(self.glided));
        self.glided = up;
        let (w, h) = self.size;
        self.frame.resize((w * h) as usize, 0);
        let mut canvas = Canvas::new(&mut self.frame, w, h, w as usize);
        let drawn = if self.dirty || now / 1000 != self.drawn_second {
            (self.dirty, self.drawn_second) = (false, now / 1000);
            self.shell.draw(state, now, status, &mut canvas, &mut self.fonts)
        } else if moved {
            self.shell.draw_moved(state, &mut canvas, &mut self.fonts)
        } else {
            Rect::default()
        };
        if drawn.is_empty() {
            // Between pictures, because the first one shouldn't have to wait for this.
            self.fonts.warm();
        }
        (!drawn.is_empty()).then_some(drawn)
    }
}
