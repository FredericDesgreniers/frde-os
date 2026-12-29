//! The screen in words, for someone who can't see it, and a way to press what is on it.
use crate::{thing::Things, Intent, Keys, Own, Shell};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_harness::State;
use fos_ui::{Rect, Selection, Target, What};

/// More than anyone listens to.
const MOST: usize = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Heading,
    #[default]
    Text,
    Button,
    /// Something to type in.
    Input,
    /// Where to ask the agent.
    Prompt,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub role: Role,
    pub text: String,
    /// What is in it, if `text` ends with that after its name: what was typed, or a moment. For
    /// the page, how often someone said where they are, so that they know if this is from before.
    pub value: String,
    /// What tells it from others that say the same. Who chooses it has to know this.
    pub key: String,
    /// Where it is on the screen, also if it first has to be scrolled there.
    pub rect: Rect,
    /// It has the focus.
    pub here: bool,
}

impl Shell {
    /// All that is on the screen, from top to bottom.
    pub fn read(&self) -> Vec<Read> {
        self.all().into_iter().map(|(read, _)| read).collect()
    }

    /// Press the one with this number in what was read. If another has taken its place since, nothing happens.
    pub fn choose(&mut self, n: usize, key: &str, state: &State) -> Option<Intent> {
        let asked = self.chooses(n, key, state);
        self.in_order(asked)
    }

    fn chooses(&mut self, n: usize, key: &str, state: &State) -> Option<Intent> {
        self.stand(n, key, state);
        match self.keys.clone() {
            // Pressed in its middle, the timeline would go to a time that nobody chose. The arrow keys move it.
            Keys::Page(i) if matches!(self.on.scene.hits[i].target, Target::Input { .. }) || self.is_timeline(&self.on.scene.hits[i].target) => None,
            Keys::Page(i) => {
                let does = self.press(i, None, state);
                // Whoever hears the screen stays on what they pressed, also where the keys are for the app.
                if self.keys == Keys::App {
                    self.keys = Keys::Page(i);
                }
                does
            }
            Keys::Own(own) => self.press_own(own, state),
            Keys::Prompt | Keys::App | Keys::Gone(_) => None,
        }
    }

    /// Give it the focus, but don't press it. The next Tab goes on from there. If nobody can tell
    /// any more which one was meant, nothing has it, and not what they came from either.
    pub fn stand(&mut self, n: usize, key: &str, state: &State) {
        self.sync(state);
        (self.led, self.stood) = (None, self.stood.wrapping_add(1));
        match self.find(n, key) {
            Some(keys) => (self.keys, self.field_marked) = (keys, Selection::ALL),
            None => self.lose(),
        }
        self.reveal_focus();
    }

    /// The prompt is always the same one, wherever it is in what was read.
    fn find(&self, n: usize, key: &str) -> Option<Keys> {
        let all = self.all();
        let prompt = || all.iter().find(|(read, _)| read.role == Role::Prompt);
        all.get(n).into_iter().chain(prompt()).find(|(read, _)| read.key == key).and_then(|(_, keys)| keys.clone())
    }

    fn all(&self) -> Vec<(Read, Option<Keys>)> {
        let mut out: Vec<(Read, Option<Keys>)> = Vec::new();
        let own = |own: Own, text: String, rect: Rect| {
            // Two can have the same name, such as the ones that undo different requests.
            let read = Read { role: Role::Button, key: format!("{text}\n{own:?}"), text, rect, here: self.keys == Keys::Own(own.clone()), ..Default::default() };
            (read, Some(Keys::Own(own)))
        };
        // The conversation covers the page.
        if !self.agent.is_open() {
            if let Some((_, name)) = self.above() {
                let text = if name == "Close" { "Close this pane".to_string() } else { format!("Back to {name}") };
                out.push(own(Own::Back, text, self.back));
            }
            if self.sky.w > 0 {
                let other = if self.night.target() > 0 { "light" } else { "dark" };
                out.push(own(Own::Theme, format!("Use the {other} theme"), self.sky));
            }
            if self.settle.w > 0 {
                out.push(own(Own::Settle, "Something needs an answer".to_string(), self.settle));
            }
            if self.on.to_end.w > 0 {
                out.push(own(Own::End, "To the end".to_string(), self.on.to_end));
            }
            for around in self.around_page().into_iter().filter(|own| self.has(own)) {
                let (text, rect) = match &around {
                    Own::Split => ("Show something beside this".to_string(), self.split),
                    Own::Next => (format!("Next pane. This is {}", self.others), self.split),
                    Own::Pane(leaf) => {
                        let pane = self.panes.others.iter().find(|p| p.leaf == *leaf);
                        (format!("Go to {}, which is beside this", pane.map_or("", |p| p.page.name())), pane.map_or(Rect::default(), |p| p.slot))
                    }
                    Own::Edge(n) => (self.name_of_edge(*n), crate::pane::rect(self.panes.edges[*n].area)),
                    _ => continue,
                };
                out.push(own(around, text, rect));
            }
            let seat = self.on.seat(self.on.scroll.target(), self.on.under(self.covered.target()));
            let shift = |r: Rect| seat.place(r);
            let hits = &self.on.scene.hits;
            let mut labels: Vec<String> = hits.iter().map(|_| String::new()).collect();
            let mut placed: Vec<Option<usize>> = hits.iter().map(|_| None).collect();
            let mut last = Rect::default();
            let (top, mut inserted) = (out.len(), Vec::new());
            for (n, said) in self.on.scene.says.iter().enumerate().filter(|(_, said)| said.what != What::Icon) {
                let (r, text) = (said.rect, &said.text);
                // What is on a button is its name.
                if let Some(i) = hits.iter().rposition(|h| h.says.contains(&n)) {
                    if placed[i].is_none() {
                        placed[i] = Some(out.len());
                        let role = match hits[i].target {
                            Target::Input { .. } => Role::Input,
                            Target::Button { .. } | Target::Zoom { .. } => Role::Button,
                            Target::Canvas { .. } | Target::Map { .. } => Role::Picture,
                        };
                        out.push((Read { role, rect: shift(hits[i].rect), here: self.keys == Keys::Page(i), ..Default::default() }, Some(Keys::Page(i))));
                    }
                    // One that is called what is written on it says that once.
                    let called = n > 0 && self.on.scene.says[n - 1].what == What::Label;
                    if !called || labels[i] != *text {
                        if !labels[i].is_empty() {
                            labels[i] += " ";
                        }
                        labels[i] += text;
                    }
                    continue;
                }
                // A button that there is no room for can't be pressed.
                if said.what == What::Label {
                    continue;
                }
                let role = match said.what {
                    What::Title => Role::Heading,
                    What::Picture => Role::Picture,
                    _ => Role::Text,
                };
                // Lines of the same text belong together.
                let goes_on = r.x == last.x && (r.y - last.y - last.h).abs() <= 1 && r.h == last.h;
                last = r;
                match out.last_mut().filter(|(o, what)| goes_on && role != Role::Picture && what.is_none() && o.role == role) {
                    Some((o, _)) => {
                        o.text += " ";
                        o.text += text;
                        o.rect = o.rect.around(&shift(r));
                    }
                    None => out.push((Read { role, text: text.clone(), rect: shift(r), ..Default::default() }, None)),
                }
            }
            let things = Things::of(&self.on.scene);
            for (i, hit) in hits.iter().enumerate() {
                let label = core::mem::take(&mut labels[i]);
                let label = match &hit.target {
                    Target::Input { called, value, .. } if value.is_empty() => called.clone(),
                    line if self.is_timeline(line) => self.history.place(),
                    Target::Input { called, value, .. } => format!("{called}: {value}"),
                    Target::Canvas { .. } if label.is_empty() => "Picture".into(),
                    Target::Button { .. } if label.is_empty() => self.on.scene.says[hit.says.clone()].iter().find(|s| s.what == What::Icon).map_or("Button".into(), |s| signed(&s.text)),
                    _ => label,
                };
                let value = match &hit.target {
                    Target::Input { value, .. } => value.clone(),
                    line if self.is_timeline(line) => self.history.when(),
                    _ => String::new(),
                };
                // Of more than anyone listens to, nobody can choose one.
                let key = if i < MOST { things.key(i).map_or(String::new(), |key| format!("{:?}\n{key}", self.on.scene_page)) } else { String::new() };
                match placed[i] {
                    // Those that were put in before it moved it on.
                    Some(n) => {
                        let read = &mut out[inserted.iter().fold(n, |n, at| if *at <= n { n + 1 } else { n })].0;
                        (read.text, read.value, read.key) = (label, value, key);
                    }
                    None => {
                        let role = match hit.target {
                            _ if self.is_timeline(&hit.target) => Role::Timeline(self.history.part()),
                            Target::Input { .. } => Role::Input,
                            Target::Button { .. } | Target::Zoom { .. } => Role::Button,
                            Target::Canvas { .. } | Target::Map { .. } => Role::Picture,
                        };
                        // Between what comes before and after it, and there at its height.
                        let of = |(_, what): &(Read, Option<Keys>)| if let Some(Keys::Page(n)) = what { Some(*n) } else { None };
                        let rect = shift(hit.rect);
                        let low = out.iter().rposition(|o| of(o).is_some_and(|n| n < i)).map_or(top, |at| at + 1);
                        let high = out[low..].iter().position(|o| of(o).is_some_and(|n| n > i)).map_or(out.len(), |at| low + at);
                        let middle = rect.y + rect.h / 2;
                        let after = |(o, _): &(Read, Option<Keys>)| o.rect.y > middle || o.rect.y + o.rect.h > middle && o.rect.x > rect.x;
                        let at = out[low..high].iter().position(after).map_or(high, |at| low + at);
                        inserted.push(at);
                        out.insert(at, (Read { role, text: label, value, key, rect, here: self.keys == Keys::Page(i) }, Some(Keys::Page(i))));
                    }
                }
            }
        }
        out.truncate(MOST);
        let prompt = if self.prompt.is_empty() { "Ask for anything".to_string() } else { format!("Ask for anything: {}", self.prompt) };
        out.push((Read { role: Role::Prompt, key: "prompt".into(), text: prompt, value: self.prompt.clone(), rect: self.agent.prompt_at()[0], here: false }, Some(Keys::Prompt)));
        for (role, text, rect) in self.agent.words() {
            out.push((Read { role, text, rect, ..Default::default() }, None));
        }
        for (rect, touch) in self.agent.buttons() {
            let name = touch.name(self.agent.is_open());
            out.push(own(Own::Agent(touch), name, rect));
        }
        if self.on.page == crate::Page::History && !self.agent.is_open() {
            for text in self.history.news() {
                out.push((Read { role: Role::News, text, ..Default::default() }, None));
            }
        }
        out.push((Read { role: Role::Page, text: self.on.page.name().into(), value: self.stood.to_string(), ..Default::default() }, None));
        out
    }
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
