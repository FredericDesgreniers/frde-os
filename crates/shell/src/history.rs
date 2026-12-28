//! The History page: any moment that is kept, as it was, and a way to bring it back.
use crate::pages::{boxed, button, card, small, text};
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_app::Program;
use fos_harness::{date, Hit, Live, Moment, Past, State, Told, Who};
use fos_ui::{Flow, Frame, Gap, Node, Pad, Shape, Size, Tone, Tracks};
use fos_json::{json, Value};

pub const SEARCH: &str = "history search";
/// Buttons for files that were different then.
const OFFERED: usize = 6;
const BAR: i32 = 44;
/// Later than anything that happens, and a number that a browser can hold.
const END: u64 = 1 << 53;
/// How large the knob on the timeline is.
const KNOB: i32 = 9;

/// What someone wants to see.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Now,
    At(Moment),
    /// The next thing that happened, or the one before.
    Later,
    Earlier,
    Find(String),
}

#[derive(Default)]
pub struct History {
    want: Option<Look>,
    /// The moment on the page. `None` is now.
    past: Option<Then>,
    oldest: u64,
    /// When that was.
    since: u64,
    /// How much has happened by now, as it was last drawn.
    pub now: u64,
    /// Where the hand holds the knob, from the left of the line, and how wide that is. There are
    /// fewer moments than pixels, or more, so only this follows the hand exactly. It goes on beyond
    /// the ends, so that the knob waits there until the hand is back.
    held: Option<(i32, i32)>,
    found: Option<Vec<Hit>>,
    /// What was looked for.
    sought: String,
}

struct Then {
    state: State,
    /// The view that was open.
    view: Option<String>,
    /// The screen as it was, with nothing to press.
    screen: Option<Node>,
}

impl History {
    pub fn see(&mut self, look: Look) {
        self.want = Some(look);
    }

    /// The view that is on the page as it was, which knows where its maps were.
    pub fn view(&self) -> Option<&fos_harness::View> {
        let then = self.past.as_ref()?;
        then.state.views.get(then.view.as_ref()?).map(|v| &**v)
    }
    /// The state that the page is about, if it's in the past.
    pub fn state(&self) -> Option<&State> {
        self.past.as_ref().map(|p| &p.state)
    }

    /// Get what was asked for, as seen on a screen. True if the page has changed.
    pub fn recall(&mut self, all: &mut dyn Past, on: u64) -> bool {
        let Some(look) = self.want.clone() else { return false };
        let (oldest, since) = all.oldest().unwrap_or((0, 0));
        let here = self.state().map_or(all.present().events, |s| s.events);
        let when = match look {
            Look::Now => {
                if !all.waiting() {
                    (self.want, self.oldest, self.since, self.past, self.found) = (None, oldest, since, None, None);
                }
                return self.want.is_none();
            }
            Look::Find(text) => {
                let found = (!text.trim().is_empty()).then(|| all.find(&text, None, 12).0);
                self.sought = text;
                if !all.waiting() {
                    (self.want, self.oldest, self.since, self.found) = (None, oldest, since, found);
                }
                return self.want.is_none();
            }
            Look::At(when) => Some(when),
            Look::Later => all.after(here).map(Moment::Event),
            Look::Earlier => all.before(here).map(Moment::Event),
        };
        let state = when.and_then(|w| all.past(w)).filter(|s| s.events < all.present().events);
        if all.waiting() {
            return false;
        }
        (self.want, self.oldest, self.since) = (None, oldest, since);
        self.past = state.map(|state| {
            let view = state.open_on(state.place(on)).map(String::from);
            Then { screen: view.as_ref().and_then(|v| screen(&state, v)), view, state }
        });
        true
    }

    pub fn action(&mut self, action: &Value, field: impl Fn(&str) -> String) -> bool {
        let look = match &action["see"] {
            Value::Number(n) => Look::At(Moment::Event(n.as_u64().unwrap_or(0))),
            Value::String(s) => match s.as_str() {
                "earlier" => Look::Earlier,
                "later" => Look::Later,
                "find" => Look::Find(field(SEARCH)),
                // `grab` has seen to it.
                "line" => return true,
                _ => Look::Now,
            },
            _ => return false,
        };
        self.see(look);
        true
    }

    /// A hand comes down on the line, which is this wide. On the knob it takes hold of that, and
    /// elsewhere the knob comes to it.
    pub fn grab(&mut self, x: i32, width: i32) {
        let knob = self.knob(self.at(self.now), width);
        if (x - knob).abs() <= KNOB + 1 {
            self.held = Some((knob, width));
        } else {
            self.held = Some((x, width));
            self.pull(0);
        }
    }

    /// The hand that holds the knob moved by this many pixels.
    pub fn pull(&mut self, by: i32) {
        let Some((x, width)) = &mut self.held else { return };
        *x = x.saturating_add(by);
        let run = (*width - 2 * KNOB).max(1);
        let along = x.saturating_sub(KNOB).clamp(0, run) as u128;
        let whole = self.now.saturating_sub(self.oldest) as u128;
        // The nearest one, so that both ends can be reached.
        let to = self.oldest + ((along * whole + run as u128 / 2) / run as u128) as u64;
        // The end is now, also if more has happened since it was drawn.
        let to = if to >= self.now { END } else { to };
        if self.want.is_some() || to.min(self.now) != self.at(self.now) {
            self.see(Look::At(Moment::Event(to)));
        }
    }

    /// The hand lets go, and the knob goes to the moment that it chose.
    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// Where the middle of the knob is for this event.
    fn knob(&self, at: u64, width: i32) -> i32 {
        let run = (width - 2 * KNOB).max(1) as u128;
        let whole = self.now.saturating_sub(self.oldest).max(1) as u128;
        let along = at.saturating_sub(self.oldest) as u128;
        KNOB + ((along * run + whole / 2) / whole).min(run) as i32
    }

    /// Where the timeline stands, for someone who can't see it.
    pub fn place(&self) -> String {
        format!("Timeline, {}", self.when())
    }
    pub fn when(&self) -> String {
        self.past.as_ref().map_or("now".into(), |p| date(p.state.now))
    }

    /// How far along the timeline this is, from 0 to 100.
    pub fn part(&self) -> u8 {
        let whole = self.now.saturating_sub(self.oldest).max(1);
        (self.at(self.now).saturating_sub(self.oldest).saturating_mul(100) / whole).min(100) as u8
    }

    /// The knob is where the hand is, also while that moment is still being fetched.
    fn at(&self, now: u64) -> u64 {
        match self.want {
            Some(Look::At(Moment::Event(n))) => n.min(now),
            _ => self.state().map_or(now, |s| s.events),
        }
    }

    /// What someone who can't see it should hear when it changes: which moment this is, and what was found.
    pub fn news(&self) -> Vec<String> {
        let moment = self.past.as_ref().map(|p| how_it_was(&p.state));
        let found = self.found.as_ref().map(|all| match all.len() {
            0 => format!("Nothing found for {}", self.sought),
            n => format!("{n} found for {}", self.sought),
        });
        moment.into_iter().chain(found).collect()
    }

    pub fn page(&self, now: &State, width: i32) -> Node {
        let shown = self.state().unwrap_or(now);
        let mut children = vec![Node::Heading { text: "History".into() }];
        let place = match &self.past {
            None => "Drag to go back in time.".to_string(),
            Some(p) => how_it_was(&p.state),
        };
        let look = fos_ui::card(fos_ui::roomy(width));
        let pad = look.pad.0[1];
        let width = width - 2 * pad;
        let x = self.held.map_or_else(|| self.knob(self.at(self.now), width), |(x, _)| x.clamp(KNOB, (width - KNOB).max(KNOB)));
        let bar = |x: i32, w: i32, color: &str| Shape { rect: Some([x, BAR / 2 - 2, w, 4]), color: color.into(), radius: 2, ..Default::default() };
        let knob = |r: i32, color: &str| Shape { circle: Some([x, BAR / 2, r]), color: color.into(), ..Default::default() };
        let line = Node::Canvas {
            width,
            height: BAR,
            background: "clear".into(),
            shapes: vec![bar(0, width, "control"), bar(0, x, "accent"), Shape { circle: Some([x, BAR / 2 + 1, KNOB + 1]), color: "black/10".into(), ..Default::default() }, knob(KNOB, "accent"), knob(KNOB - 2, "white")],
            wide: false, stretch: false,
            action: json!({"see": "line"}),
        };
        // What its two ends are.
        let mut start = small(if self.since == 0 { "The start".into() } else { date(self.since) }, Tone::Muted);
        if let Node::Text(t) = &mut start {
            t.place.width = Some(Size::Fill(1));
        }
        let mut end = small("Now", Tone::Muted);
        if let Node::Text(t) = &mut end {
            t.place.width = Some(Size::Fill(1));
            t.align = Some(fos_ui::Align::End);
        }
        let earlier = button("Earlier", json!({"see": "earlier"}));
        let ends = |children| boxed(Frame { flow: Flow::Row, align: Some(fos_ui::Align::Center), children, ..Default::default() });
        // There is nothing later than now, so its one button fits between the ends.
        let time = if self.past.is_none() {
            vec![line, ends(vec![start, earlier, end])]
        } else {
            let steps = vec![earlier, button("Later", json!({"see": "later"})), button("Back to now", json!({"see": "now"}))];
            vec![line, ends(vec![start, end]), boxed(Frame { pad: Pad([6, 0, 0, 0]), children: vec![Node::Row { children: steps }], ..Default::default() })]
        };
        children.push(boxed(Frame { gap: Gap(6, 0), pad: Pad([8, pad, pad, pad]), children: time, ..look }));
        // Below the line, because it can take more lines or fewer, and what a hand holds has to stay there.
        children.push(text(place, if self.past.is_some() { Tone::Accent } else { Tone::Muted }));

        if let Some(p) = &self.past {
            children.extend(self.offers(&p.state, now));
        }
        let input = Node::Input { name: SEARCH.into(), label: String::new(), placeholder: "Search what happened".into(), value: String::new(), send: false, focus: false, lines: 1, place: Default::default(), rest: Default::default() };
        children.push(boxed(Frame { flow: Flow::Row, gap: Gap(12, 12), align: Some(fos_ui::Align::End), children: vec![input, button("Search", json!({"see": "find"}))], ..Default::default() }));
        let mut search = vec![];
        for h in self.found.iter().flatten() {
            search.push(found(&format!("{}: {}", h.told.who.map_or("", Who::name), h.told.what), &date(h.at), json!({"see": h.event})));
        }
        if self.found.as_ref().is_some_and(Vec::is_empty) {
            search.push(text("Nothing found.", Tone::Muted));
        }
        if !search.is_empty() {
            children.push(card("", search));
        }
        children.push(Node::Heading { text: if self.past.is_some() { "Just before this" } else { "What just happened" }.into() });
        children.push(card("", happened(shown)));
        Node::Column { children }
    }

    /// What was different then, and buttons to bring it back.
    fn offers(&self, then: &State, now: &State) -> Vec<Node> {
        let event = then.events;
        let mut out = vec![];
        let mut back = vec![];
        if let Some((p, name)) = self.past.as_ref().and_then(|p| Some((p, p.view.as_ref()?))) {
            out.extend(p.screen.clone().map(|s| card(&format!("{name}, as it was"), vec![s])));
            back.push(button(format!("Bring {name} back like this"), json!({"do": "rewind", "event": event, "view": name})));
        }
        let (mut changed, _) = then.differs(now);
        changed.retain(|p| then.files.contains_key(p));
        for path in changed.iter().take(OFFERED) {
            let label = if now.files.contains_key(path) { format!("Bring back the old {path}") } else { format!("Bring back {path}") };
            back.push(button(label, json!({"do": "rewind", "event": event, "file": path})));
        }
        if changed.len() > OFFERED {
            out.push(text(format!("{} files were different then.", changed.len()), Tone::Muted));
        }
        back.push(button("Bring everything back", json!({"do": "rewind", "event": event})));
        out.extend(back.chunks(3).map(|c| Node::Row { children: c.to_vec() }));
        out
    }
}

fn how_it_was(then: &State) -> String {
    // Many things can happen within a minute.
    let last = then.diary.back().map_or(String::new(), |t| format!(", just after: {}", t.what));
    format!("How it was on {}{last}.", date(then.now))
}

/// Something that was found, to go to.
fn found(what: &str, when: &str, action: Value) -> Node {
    let mut words = fos_ui::Text { text: what.into(), lines: 1, ..Default::default() };
    words.place.width = Some(Size::Fill(1));
    let children = vec![Node::Text(alloc::boxed::Box::new(words)), small(when, Tone::Muted)];
    boxed(Frame { flow: Flow::Row, gap: Gap(12, 12), pad: Pad([11, 0, 11, 0]), align: Some(fos_ui::Align::Baseline), action, children, ..Default::default() })
}

/// What happened last, newest first, with who did it.
fn happened(s: &State) -> Vec<Node> {
    let mut out: Vec<Node> = vec![];
    let mut last = None;
    for Told { who: by, what } in s.diary.iter().rev() {
        // Said once for all that it did in a row.
        let who = by.filter(|_| core::mem::replace(&mut last, *by) != *by).map_or("", Who::name);
        let who = Node::Text(alloc::boxed::Box::new(fos_ui::Text { text: who.into(), bold: Some(true), lines: 1, ..Default::default() }));
        out.extend([who, text(what.as_str(), Tone::Normal)]);
    }
    if out.is_empty() {
        return vec![text("Nothing yet.", Tone::Muted)];
    }
    let columns = Some(Tracks::Each(vec![Size::Px(76), Size::Fill(1)]));
    vec![boxed(Frame { flow: Flow::Grid, columns, gap: Gap(8, 12), children: out, ..Default::default() })]
}

/// The view that was open, drawn from the state then.
fn screen(s: &State, view: &str) -> Option<Node> {
    let v = s.views.get(view)?;
    let live = Live(s, s.now);
    let mut tree = if v.is_app() {
        let why = |e: String| text(e, Tone::Bad);
        Program::new(&v.code, v.born, &live).and_then(|p| p.view(&v.vars, &live)).unwrap_or_else(why)
    } else {
        v.tree.clone()
    };
    tree.still();
    Some(tree)
}
