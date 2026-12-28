//! The screen in words, for someone who can't see it, and a way to press what is on it.
use crate::{Intent, Own, Shell};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_harness::State;
use fos_ui::{Rect, Selection, Target};

/// More than anyone listens to.
const MOST: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Heading,
    Text,
    Button,
    /// Something to type in.
    Input,
    Picture,
    /// Where in time History is, from 0 to 100. The arrow keys move it.
    Timeline(u8),
    /// What the agent just said, or asks.
    Said,
    /// The same, while more of it is still coming.
    Saying,
    /// What changed on the page and is worth saying. It's also on the page itself.
    News,
    /// The name of the whole page. It comes last.
    Page,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub role: Role,
    pub text: String,
    /// Where it is on the screen, also if it first has to be scrolled there.
    pub rect: Rect,
    /// It has the focus.
    pub here: bool,
}

#[derive(Clone, Copy)]
enum What {
    Hit(usize),
    Own(Own),
    Prompt,
}

impl Shell {
    /// All that is on the screen, from top to bottom.
    pub fn read(&self) -> Vec<Read> {
        self.all().into_iter().map(|(read, _)| read).collect()
    }

    /// Press the one with this number in what was read. If another has taken its place since, nothing happens.
    pub fn choose(&mut self, n: usize, text: &str, state: &State) -> Option<Intent> {
        self.sync(state);
        match self.find(n, text)? {
            // Pressed in its middle, the timeline would go to a time that nobody chose. The arrow keys move it.
            What::Hit(i) if matches!(self.scene.hits[i].target, Target::Input { .. }) || is_timeline(&self.scene.hits[i].target) => {}
            What::Hit(i) => return self.press(i, None, state),
            What::Own(own) => return self.press_own(own, state),
            What::Prompt => self.playing = false,
        }
        self.stand(n, text, state);
        None
    }

    /// Give it the focus, but don't press it. The next Tab goes on from there.
    pub fn stand(&mut self, n: usize, text: &str, state: &State) {
        self.sync(state);
        let Some(what) = self.find(n, text) else { return };
        (self.focus, self.pick, self.field_marked) = match what {
            What::Hit(i) => (Some(i), None, Selection::ALL),
            What::Own(own) => (None, Some(own), Selection::ALL),
            What::Prompt => (None, None, Selection::ALL),
        };
        self.reveal_focus();
    }

    fn find(&self, n: usize, text: &str) -> Option<What> {
        self.all().into_iter().nth(n).filter(|(read, _)| read.text == text)?.1
    }

    fn all(&self) -> Vec<(Read, Option<What>)> {
        let mut out: Vec<(Read, Option<What>)> = Vec::new();
        let own = |own: Own, text: String, rect: Rect| {
            let read = Read { role: Role::Button, text, rect, here: self.pick == Some(own) };
            (read, Some(What::Own(own)))
        };
        // The conversation covers the page.
        if !self.agent.is_open() {
            if let Some((_, name)) = self.above() {
                out.push(own(Own::Back, format!("Back to {name}"), self.back));
            }
            if self.settle.w > 0 {
                out.push(own(Own::Settle, "Something needs an answer".to_string(), self.settle));
            }
            let shift = |r: Rect| Rect { x: r.x + self.content.x, y: r.y + self.content.y - self.scroll.target(), ..r };
            let hits = &self.scene.hits;
            let mut labels: Vec<String> = hits.iter().map(|_| String::new()).collect();
            let mut placed: Vec<Option<usize>> = hits.iter().map(|_| None).collect();
            let mut last = Rect::default();
            let (top, mut inserted) = (out.len(), Vec::new());
            for (r, title, text) in self.scene.words() {
                // What is on a button is its name.
                if let Some(i) = hits.iter().rposition(|h| h.rect.contains(r.x + r.w / 2, r.y + r.h / 2)) {
                    if placed[i].is_none() {
                        placed[i] = Some(out.len());
                        let role = match hits[i].target {
                            Target::Input { .. } => Role::Input,
                            Target::Button { .. } => Role::Button,
                            Target::Canvas { .. } => Role::Picture,
                        };
                        out.push((Read { role, text: String::new(), rect: shift(hits[i].rect), here: self.focus == Some(i) }, Some(What::Hit(i))));
                    }
                    if !labels[i].is_empty() {
                        labels[i] += " ";
                    }
                    labels[i] += &text;
                    continue;
                }
                let role = if title { Role::Heading } else { Role::Text };
                // Lines of the same text belong together.
                let goes_on = r.x == last.x && (r.y - last.y - last.h).abs() <= 1 && r.h == last.h;
                last = r;
                match out.last_mut().filter(|(o, what)| goes_on && what.is_none() && o.role == role) {
                    Some((o, _)) => {
                        o.text += " ";
                        o.text += &text;
                        o.rect = o.rect.around(&shift(r));
                    }
                    None => out.push((Read { role, text, rect: shift(r), here: false }, None)),
                }
            }
            for (i, hit) in hits.iter().enumerate() {
                let label = core::mem::take(&mut labels[i]);
                let label = match &hit.target {
                    Target::Input { called, value, .. } if value.is_empty() => called.clone(),
                    line if is_timeline(line) => self.history.place(),
                    Target::Input { called, value, .. } => format!("{called}: {value}"),
                    Target::Canvas { .. } if label.is_empty() => "Picture".into(),
                    Target::Button { .. } if label.is_empty() => self.scene.sign(hit.rect).map_or("Button".into(), signed),
                    _ => label,
                };
                match placed[i] {
                    // Those that were put in before it moved it on.
                    Some(n) => out[inserted.iter().fold(n, |n, at| if *at <= n { n + 1 } else { n })].0.text = label,
                    None => {
                        let role = match hit.target {
                            _ if is_timeline(&hit.target) => Role::Timeline(self.history.part()),
                            Target::Input { .. } => Role::Input,
                            Target::Button { .. } => Role::Button,
                            Target::Canvas { .. } => Role::Picture,
                        };
                        // Between what comes before and after it, and there at its height.
                        let of = |(_, what): &(Read, Option<What>)| if let Some(What::Hit(n)) = what { Some(*n) } else { None };
                        let rect = shift(hit.rect);
                        let low = out.iter().rposition(|o| of(o).is_some_and(|n| n < i)).map_or(top, |at| at + 1);
                        let high = out[low..].iter().position(|o| of(o).is_some_and(|n| n > i)).map_or(out.len(), |at| low + at);
                        let middle = rect.y + rect.h / 2;
                        let after = |(o, _): &(Read, Option<What>)| o.rect.y > middle || o.rect.y + o.rect.h > middle && o.rect.x > rect.x;
                        let at = out[low..high].iter().position(after).map_or(high, |at| low + at);
                        inserted.push(at);
                        out.insert(at, (Read { role, text: label, rect, here: self.focus == Some(i) }, Some(What::Hit(i))));
                    }
                }
            }
        }
        out.truncate(MOST);
        let prompt = if self.prompt.is_empty() { "Ask for anything".to_string() } else { format!("Ask for anything: {}", self.prompt) };
        out.push((Read { role: Role::Input, text: prompt, rect: self.agent.prompt_at()[0], here: false }, Some(What::Prompt)));
        for (role, text, rect) in self.agent.words() {
            out.push((Read { role, text, rect, here: false }, None));
        }
        for (i, (rect, touch)) in self.agent.buttons().into_iter().enumerate() {
            out.push(own(Own::Agent(i), touch.name(self.agent.is_open()), rect));
        }
        if self.page == crate::Page::History && !self.agent.is_open() {
            for text in self.history.news() {
                out.push((Read { role: Role::News, text, rect: Rect::default(), here: false }, None));
            }
        }
        out.push((Read { role: Role::Page, text: self.page.name().into(), rect: Rect::default(), here: false }, None));
        out
    }
}

fn is_timeline(target: &Target) -> bool {
    matches!(target, Target::Canvas { action, .. } if action["see"] == "line")
}

/// What an icon says that has a button of its own.
fn signed(name: &str) -> String {
    match name {
        "square-check" | "circle-check" => "Checked".into(),
        "square" | "circle" => "Not checked".into(),
        "x" => "Close".into(),
        "trash-2" | "trash" => "Delete".into(),
        "plus" => "Add".into(),
        "minus" => "Less".into(),
        name => name.replace('-', " "),
    }
}
