//! The machine without its kernel, for a web page. The page's worker has the
//! disk, the clock, the keys and the way to the internet, and hands them in.
//!
//! Owns: what the kernel does, when a browser takes its place: opening the disk, the order of the main loop, the border with JavaScript, and which sites the page may reach.
//! Never: decides what a command, an effect or its result means, or lays out the screen.
//! Instead: rules go in `harness`, requests in `effects`, pages in `shell`, and what costs money on the website's server.
//! Distrusts: what the page passes on: names of keys, places, sizes, and answers from the internet.
#[cfg(target_arch = "wasm32")]
mod browser;
mod sites;

use fos_effects::Carrier;
use fos_harness::{Actor, EffectKind, EffectResult, Fatal, Outcome, Runtime, State};
use fos_log::{BlockDevice, OpenError};
use fos_net::{Request, Response};
use fos_shell::{Demo, Edit, Intent, Key, Outside, Shell, Status, To};
use fos_ui::{Canvas, Fonts, Rect};
use serde::Deserialize;
use sites::Fetches;

pub use sites::SERVICES;
/// Always this list: a computer can be built with another one, which may be private.
const EXTENSIONS: &[fos_harness::Extension] = include!("../../../extensions/web.rs");
/// Sizes of screen we draw, also in `page/index.html`. A larger window sees it stretched, and blurred.
const WIDTHS: (i32, i32) = (320, 5120);
const HEIGHTS: (i32, i32) = (320, 2880);

/// Something that happened in the page.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// As in a browser's `KeyboardEvent.key`, or what to do to the text, such as `EraseWordLeft`.
    Key(String),
    Click(i32, i32),
    /// The pointer moved with its button down.
    Drag(i32, i32),
    /// Pixels, downwards.
    Wheel(i32),
    Size(i32, i32),
    Online(bool),
    /// The answer to a request. Its body comes separately.
    Answer { id: u64, status: u16, headers: Vec<(String, String)>, truncated: bool },
    /// More of an answer that is still coming, as the body.
    Part { id: u64 },
    /// A request got no answer, so nobody knows whether it arrived.
    Failed { id: u64, reason: String },
    /// The visitor signed in to Google, and this proves it for so many seconds.
    Google { token: String, seconds: u64 },
    /// The page can connect a Google account.
    #[serde(rename = "can_connect")]
    CanConnect,
    /// Whether that worked, for someone who just tried.
    Connected(bool),
}

/// The key we know for a browser's name of it.
fn key(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Key::Char(c));
    }
    Some(match name {
        "Enter" => Key::Enter,
        "Backspace" => Key::Backspace,
        "Tab" => Key::Tab,
        "BackTab" => Key::BackTab,
        "Escape" => Key::Esc,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Meta" => Key::Agent,
        "All" => Key::Edit(Edit::All),
        "Copy" => Key::Edit(Edit::Copy),
        "Cut" => Key::Edit(Edit::Cut),
        _ => return edit(name).or_else(|| Some(Key::F(name.strip_prefix('F')?.parse().ok()?))),
    })
}

fn edit(name: &str) -> Option<Key> {
    let ways = ["Move", "Select", "Erase"];
    let (way, to) = ways.iter().find_map(|w| Some((*w, name.strip_prefix(w)?)))?;
    let to = match to {
        "Left" => To::Left,
        "Right" => To::Right,
        "WordLeft" => To::WordLeft,
        "WordRight" => To::WordRight,
        "Start" => To::Start,
        "End" => To::End,
        _ => return None,
    };
    Some(Key::Edit(match way {
        "Move" => Edit::Move(to),
        "Select" => Edit::Select(to),
        _ => Edit::Erase(to),
    }))
}

/// The model that the website's server asks.
#[derive(Deserialize)]
struct Model {
    name: String,
    maker: String,
    id: String,
}

/// What the page has to do after a step.
#[derive(Default)]
pub struct Step {
    pub requests: Vec<(u64, Request)>,
    /// The part of the picture that changed.
    pub drawn: Option<Rect>,
    /// Where the texts are that can be typed in, if that changed.
    pub texts: Option<Vec<Rect>>,
    /// Text for the browser's clipboard.
    pub copied: Option<String>,
    /// What only the page can do for someone who asks for it.
    pub outside: Option<Outside>,
    /// Turn off, or on again.
    pub power: Option<bool>,
}

pub struct Machine<D> {
    rt: Runtime<D>,
    shell: Shell,
    fonts: Fonts,
    carrier: Carrier,
    fetches: Fetches,
    online: bool,
    durable: bool,
    size: (i32, i32),
    frame: Vec<u32>,
    dirty: bool,
    seen: (u64, u64),
    texts: Vec<Rect>,
    glided: u64,
    drawn_second: u64,
}

impl<D: BlockDevice> Machine<D> {
    /// Start from what is on the disk, setting it up if it's blank. `durable`
    /// is false for a disk that is gone when the page closes.
    pub fn open(mut dev: D, now: u64, salt: u64, durable: bool) -> Result<Self, Fatal> {
        let mut formatted = false;
        let rt = loop {
            match Runtime::open(dev, now, EXTENSIONS) {
                Ok((rt, _)) => break rt,
                Err((Fatal::Open(OpenError::Blank), Some(d))) if !formatted => {
                    dev = Runtime::format(d, salt | 1)?;
                    formatted = true;
                }
                // Never write to a disk we don't understand.
                Err((e, _)) => return Err(e),
            }
        };
        let Model { name, maker, id } = serde_json::from_str(include_str!("../page/model.json")).expect("model.json is a model");
        let shell = Shell::new(rt.state()).demo(Demo { model: name, maker, id, credits: sites::credits(), can_connect: false });
        Ok(Machine {
            rt, shell, fonts: Fonts::new(), carrier: Carrier::new(SERVICES), fetches: Fetches::default(), online: true, durable,
            size: (1280, 800), frame: Vec::new(), dirty: true, seen: (0, 0), texts: Vec::new(), glided: 0, drawn_second: 0,
        })
    }

    pub fn state(&self) -> &State {
        self.rt.state()
    }
    pub fn into_device(self) -> D {
        self.rt.into_device()
    }
    /// Tell the user something, until they press a key.
    pub fn notify(&mut self, text: String) {
        self.shell.notify(text);
        self.dirty = true;
    }
    /// Where the texts are that can be typed in.
    pub fn texts(&self) -> &[Rect] {
        &self.texts
    }
    /// The picture, and its width.
    pub fn frame(&self) -> (&[u32], i32) {
        (&self.frame, self.size.0)
    }

    pub fn event(&mut self, now: u64, event: Event, body: &[u8]) -> Result<(), Fatal> {
        self.dirty = true;
        let (w, h) = self.size;
        let on_screen = |x: i32, y: i32| (x.clamp(0, w - 1), y.clamp(0, h - 1));
        let intent = match event {
            Event::Key(name) => key(&name).and_then(|k| self.shell.key(k, self.rt.state())),
            Event::Click(x, y) => {
                let (x, y) = on_screen(x, y);
                self.shell.click(x, y, self.rt.state())
            }
            Event::Drag(x, y) => {
                let (x, y) = on_screen(x, y);
                self.shell.drag(x, y);
                None
            }
            Event::Wheel(d) => {
                self.shell.wheel(d);
                None
            }
            Event::Size(w, h) => {
                self.size = (w.clamp(WIDTHS.0, WIDTHS.1), h.clamp(HEIGHTS.0, HEIGHTS.1));
                None
            }
            Event::Online(on) => {
                self.online = on;
                None
            }
            Event::Answer { id, status, headers, truncated } => {
                self.fetches.answered(id, Response { status, headers, body: body.to_vec(), truncated });
                None
            }
            Event::Part { id } => {
                self.fetches.grew(id, body);
                None
            }
            Event::Failed { id, reason } => {
                self.fetches.failed(id, reason);
                None
            }
            Event::CanConnect => {
                self.shell.can_connect();
                None
            }
            Event::Connected(all) => {
                // The page may say so, but only the proof counts.
                self.shell.notify(if all && self.fetches.knows_visitor() { "Connected to Google for an hour." } else { "Not connected. Google has to allow both calendar and mail." }.into());
                None
            }
            Event::Google { token, seconds } => {
                self.fetches.signed_in(token, seconds);
                None
            }
        };
        let outcome = match intent {
            Some(Intent::User(c)) => self.rt.submit(now, Actor::User, c)?,
            Some(Intent::View { name, action }) => self.rt.submit_raw(now, &name, &action)?,
            None => return Ok(()),
        };
        if let Outcome::Rejected(why) = outcome {
            self.shell.notify(why);
        }
        Ok(())
    }

    /// Go once around the main loop. `up` counts milliseconds and never jumps.
    pub fn step(&mut self, now: u64, up: u64) -> Result<Step, Fatal> {
        let mut out = Step { copied: self.shell.take_copied(), outside: self.shell.take_outside(), ..Step::default() };
        if let Some(c) = self.shell.left(self.rt.state()) {
            self.rt.submit(now, Actor::User, c)?;
        }
        self.rt.network(now, self.online.then(|| "through your browser".into()))?;
        for (id, text) in self.carrier.growing(&mut self.fetches) {
            self.rt.answering(id, &text);
        }
        for (id, result) in self.carrier.finished(&mut self.fetches, up) {
            self.rt.effect_done(now, id, result)?;
        }
        let state = self.rt.state();
        self.carrier.keep(&mut self.fetches, up, |id| state.effects.contains_key(&id));
        for start in self.rt.pump(now)? {
            if let EffectKind::Power { reboot } = start.kind {
                out.power = Some(reboot);
            } else if !self.carrier.start(&mut self.fetches, up, &start) {
                self.rt.effect_done(now, start.id, EffectResult::Failed("that can't be done".into()))?;
            }
        }
        out.requests = self.fetches.due(up);

        let seen = (self.rt.state().events, self.rt.beat());
        self.dirty |= self.shell.recall(&mut self.rt) || seen != self.seen;
        self.seen = seen;
        // The page calls this once for every picture that the display shows.
        let moved = self.shell.glide(up.saturating_sub(self.glided));
        self.glided = up;
        let (w, h) = self.size;
        self.frame.resize((w * h) as usize, 0);
        let mut canvas = Canvas::new(&mut self.frame, w, h, w as usize);
        let state = self.rt.state();
        let drawn = if self.dirty || now / 1000 != self.drawn_second {
            (self.dirty, self.drawn_second) = (false, now / 1000);
            self.shell.draw(state, now, Status { durable: self.durable, saying: self.rt.saying() }, &mut canvas, &mut self.fonts)
        } else if moved {
            self.shell.draw_moved(state, &mut canvas, &mut self.fonts)
        } else {
            Rect::default()
        };
        if drawn.is_empty() {
            // Between pictures, because the first one shouldn't have to wait for this.
            self.fonts.warm();
        }
        let texts = self.shell.texts();
        if texts != self.texts {
            out.texts = Some(texts.clone());
            self.texts = texts;
        }
        out.drawn = (!drawn.is_empty()).then_some(drawn);
        Ok(out)
    }
}
