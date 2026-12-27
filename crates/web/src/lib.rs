//! The machine without its kernel, for a web page. The page's worker has the
//! disk, the clock, the keys and the way to the internet, and hands them in.
//!
//! Owns: what the kernel does, when a browser takes its place: opening the disk, the order of the main loop, and the border with JavaScript.
//! Never: decides what a command, an effect or its result means, or lays out the screen.
//! Instead: rules go in `harness`, requests in `effects`, pages in `shell`, and what costs money or reaches other sites on the server.
//! Distrusts: what the page passes on: names of keys, places, sizes, and answers from the internet.
#[cfg(target_arch = "wasm32")]
mod browser;

use fos_effects::{Carrier, Wire};
use fos_harness::{Actor, EffectKind, EffectResult, Fatal, Outcome, Runtime, State};
use fos_log::{BlockDevice, OpenError};
use fos_net::{Failure, Request, Response, MAX_BODY};
use fos_shell::{Edit, Intent, Key, Moved, Shell, Status, To};
use fos_ui::{Canvas, Fonts, Rect};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Where the page finds the model and the way to other sites.
pub const SERVICES: &str = "/os/api";
const FRAME_MS: u64 = 16;
/// Sizes of screen we draw, also in `page/index.html`. A larger window sees it stretched, and blurred.
const WIDTHS: (i32, i32) = (320, 5120);
const HEIGHTS: (i32, i32) = (320, 2880);

/// Something that happened in the page.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// As in a browser's `KeyboardEvent.key`, or what to do to the text, such as `EraseWordLeft`.
    Key(String),
    Click(i32, i32),
    /// The pointer moved with its button down.
    Drag(i32, i32),
    /// Pixels, downwards.
    Wheel(i32),
    /// One of the requests that the page suggests.
    Ask(String),
    Size(i32, i32),
    Online(bool),
    /// The answer to a request. Its body comes separately.
    Answer { id: u64, status: u16, headers: Vec<(String, String)>, truncated: bool },
    /// `refused` means that it certainly didn't happen.
    Failed { id: u64, reason: String, refused: bool },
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

/// Requests that the page carries out.
#[derive(Default)]
struct Fetches {
    new: Vec<(u64, Request)>,
    /// Those the page is busy with.
    busy: BTreeMap<u64, Request>,
    done: Vec<(u64, Result<Response, Failure>)>,
}

impl Wire for Fetches {
    fn start(&mut self, _: u64, id: u64, request: Request) {
        self.busy.insert(id, request.clone());
        self.new.push((id, request));
    }
    fn keep(&mut self, _: u64, wanted: impl Fn(u64) -> bool) {
        self.busy.retain(|id, _| wanted(*id));
    }
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        std::mem::take(&mut self.done)
    }
}

/// What the page has to do after a step.
#[derive(Default)]
pub struct Step {
    pub requests: Vec<(u64, Request)>,
    /// The part of the picture that changed.
    pub drawn: Option<Rect>,
    /// Text for the browser's clipboard.
    pub copied: Option<String>,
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
    glided: u64,
    drawn_second: u64,
}

impl<D: BlockDevice> Machine<D> {
    /// Start from what is on the disk, setting it up if it's blank. `durable`
    /// is false for a disk that is gone when the page closes.
    pub fn open(mut dev: D, now: u64, salt: u64, durable: bool) -> Result<Self, Fatal> {
        let mut formatted = false;
        let rt = loop {
            match Runtime::open(dev, now) {
                Ok((rt, _)) => break rt,
                Err((Fatal::Open(OpenError::Blank), Some(d))) if !formatted => {
                    dev = Runtime::format(d, salt | 1)?;
                    formatted = true;
                }
                // Never write to a disk we don't understand.
                Err((e, _)) => return Err(e),
            }
        };
        let mut fonts = Fonts::new();
        fonts.warm();
        let shell = Shell::new(rt.state());
        Ok(Machine {
            rt, shell, fonts, carrier: Carrier::new(SERVICES), fetches: Fetches::default(), online: true, durable,
            size: (1280, 800), frame: Vec::new(), dirty: true, seen: (0, 0), glided: 0, drawn_second: 0,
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
    /// The picture, and its width.
    pub fn frame(&self) -> (&[u32], i32) {
        (&self.frame, self.size.0)
    }

    pub fn event(&mut self, now: u64, event: Event, body: &[u8]) -> Result<(), Fatal> {
        self.dirty = true;
        let intent = match event {
            Event::Key(name) => key(&name).and_then(|k| self.shell.key(k, self.rt.state())),
            Event::Click(x, y) => self.shell.click(x, y, self.rt.state()),
            Event::Drag(x, y) => {
                self.shell.drag(x, y);
                None
            }
            Event::Wheel(d) => {
                self.shell.wheel(d);
                None
            }
            Event::Ask(text) => self.shell.say(&text, self.rt.state()),
            Event::Size(w, h) => {
                self.size = (w.clamp(WIDTHS.0, WIDTHS.1), h.clamp(HEIGHTS.0, HEIGHTS.1));
                None
            }
            Event::Online(on) => {
                self.online = on;
                None
            }
            Event::Answer { id, status, headers, truncated } => {
                let cut = &body[..body.len().min(MAX_BODY)];
                let truncated = truncated || cut.len() < body.len();
                self.answered(id, |_| Ok(Response { status, headers, body: cut.to_vec(), truncated }));
                None
            }
            Event::Failed { id, reason, refused } => {
                self.answered(id, |request| Err(Failure::of(request, !refused, reason)));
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

    fn answered(&mut self, id: u64, result: impl FnOnce(&Request) -> Result<Response, Failure>) {
        if let Some(request) = self.fetches.busy.remove(&id) {
            self.fetches.done.push((id, result(&request)));
        }
    }

    /// Go once around the main loop. `up` counts milliseconds and never jumps.
    pub fn step(&mut self, now: u64, up: u64) -> Result<Step, Fatal> {
        let mut out = Step { copied: self.shell.take_copied(), ..Step::default() };
        if let Some(c) = self.shell.left(self.rt.state()) {
            self.rt.submit(now, Actor::User, c)?;
        }
        self.rt.network(now, self.online.then(|| "through your browser".into()))?;
        for (id, result) in self.carrier.finished(&mut self.fetches) {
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
        out.requests = std::mem::take(&mut self.fetches.new);

        let seen = (self.rt.state().events, self.rt.beat());
        self.dirty |= seen != self.seen;
        self.seen = seen;
        let mut moved = Moved::Nothing;
        if up >= self.glided + FRAME_MS {
            moved = self.shell.glide(up - self.glided);
            self.glided = up;
        }
        let (w, h) = self.size;
        self.frame.resize((w * h) as usize, 0);
        let mut canvas = Canvas::new(&mut self.frame, w, h, w as usize);
        if self.dirty || moved == Moved::Everything || now / 1000 != self.drawn_second {
            self.shell.draw(self.rt.state(), now, Status { durable: self.durable }, &mut canvas, &mut self.fonts);
            out.drawn = Some(canvas.size);
            (self.dirty, self.drawn_second) = (false, now / 1000);
        } else if moved == Moved::Agent {
            out.drawn = Some(self.shell.draw_agent(self.rt.state(), &mut canvas, &mut self.fonts).intersect(&Rect::new(0, 0, w, h)));
        }
        Ok(out)
    }
}
