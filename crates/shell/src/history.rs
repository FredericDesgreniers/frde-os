//! The History page: any moment that is kept, as it was, and a way to bring it back.
use crate::pages::{boxed, button, card, small, text};
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_app::Program;
use fos_harness::{date, Chat, Hit, Live, Moment, Past, State};
use fos_ui::{Flow, Frame, Gap, Node, Pad, Shape, Size, Tone, Tracks};
use serde_json::{json, Value};

const LINES: usize = 40;
pub const SEARCH: &str = "history search";
/// Buttons for files that were different then.
const OFFERED: usize = 6;
const BAR: i32 = 44;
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

    /// `at` is where on the timeline someone pressed.
    pub fn action(&mut self, action: &Value, at: Option<(i32, i32)>, now: u64, field: impl Fn(&str) -> String) -> bool {
        let look = match &action["see"] {
            Value::Number(n) => Look::At(Moment::Event(n.as_u64().unwrap_or(0))),
            Value::String(s) => match (s.as_str(), at) {
                ("earlier", _) => Look::Earlier,
                ("later", _) => Look::Later,
                ("find", _) => Look::Find(field(SEARCH)),
                ("line", Some((x, _))) => {
                    let width = action["width"].as_i64().unwrap_or(1).max(1);
                    let part = (x as i64).clamp(0, width) as u64;
                    Look::At(Moment::Event(self.oldest.saturating_add(now.saturating_sub(self.oldest).saturating_mul(part) / width as u64)))
                }
                _ => Look::Now,
            },
            _ => return false,
        };
        self.see(look);
        true
    }

    /// A hand moved the knob by this many pixels, on a line this wide.
    pub fn slide(&mut self, by: i32, width: i64, now: &State) {
        let at = match self.want {
            Some(Look::At(Moment::Event(n))) => n,
            _ => self.state().unwrap_or(now).events,
        };
        let all = now.events.saturating_sub(self.oldest) as i128;
        let to = (at as i128 + by as i128 * all / width.max(1) as i128).clamp(self.oldest as i128, now.events as i128);
        self.see(Look::At(Moment::Event(to as u64)));
    }

    /// Where the timeline stands, for someone who can't see it.
    pub fn place(&self) -> String {
        format!("Timeline, {}", self.past.as_ref().map_or("now".into(), |p| date(p.state.now)))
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
        children.push(text(place, if self.past.is_some() { Tone::Accent } else { Tone::Muted }));

        let whole = now.events.saturating_sub(self.oldest).max(1);
        let at = self.at(now.events);
        let pad = if width >= 560 { 20 } else { 16 };
        let width = width - 2 * pad;
        let x = (at.saturating_sub(self.oldest).saturating_mul((width - 2 * KNOB).max(1) as u64) / whole) as i32 + KNOB;
        let bar = |x: i32, w: i32, color: &str| Shape { rect: Some([x, BAR / 2 - 2, w, 4]), color: color.into(), radius: 2, ..Default::default() };
        let knob = |r: i32, color: &str| Shape { circle: Some([x, BAR / 2, r]), color: color.into(), ..Default::default() };
        let line = Node::Canvas {
            width,
            height: BAR,
            background: "clear".into(),
            shapes: vec![bar(0, width, "control"), bar(0, x, "accent"), Shape { circle: Some([x, BAR / 2 + 1, KNOB + 1]), color: "black/10".into(), ..Default::default() }, knob(KNOB, "accent"), knob(KNOB - 2, "white")],
            wide: false, stretch: false,
            action: json!({"see": "line", "width": width}),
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
        children.push(boxed(Frame { gap: Gap(6, 0), pad: Pad([8, pad, pad, pad]), radius: 16, fill: fos_ui::Fill(vec!["card".into()]), border: "edge".into(), children: time, ..Default::default() }));

        if let Some(p) = &self.past {
            children.extend(self.offers(&p.state, now));
        }
        let input = Node::Input { name: SEARCH.into(), label: String::new(), placeholder: "Search what happened".into(), value: String::new(), lines: 1, place: Default::default(), rest: Default::default() };
        children.push(boxed(Frame { flow: Flow::Row, gap: Gap(12, 12), align: Some(fos_ui::Align::End), children: vec![input, button("Search", json!({"see": "find"}))], ..Default::default() }));
        let mut search = vec![];
        for h in self.found.iter().flatten() {
            let (by, what) = h.line.split_once(' ').unwrap_or(("", &h.line));
            let what = told(what.trim_start(), now).unwrap_or_else(|| what.trim().into());
            search.push(found(&format!("{}: {what}", doer(by)), &date(h.at), json!({"see": h.event})));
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
    let last = then.recent.iter().rev().find_map(|l| told(l.split_once(' ')?.1.trim_start(), then));
    format!("How it was on {}{}.", date(then.now), last.map_or(String::new(), |l| format!(", just after: {l}")))
}

/// Something that was found, to go to.
fn found(what: &str, when: &str, action: Value) -> Node {
    let mut words = fos_ui::Text { text: what.into(), lines: 1, ..Default::default() };
    words.place.width = Some(Size::Fill(1));
    let children = vec![Node::Text(alloc::boxed::Box::new(words)), small(when, Tone::Muted)];
    boxed(Frame { flow: Flow::Row, gap: Gap(12, 12), pad: Pad([11, 0, 11, 0]), align: Some(fos_ui::Align::Baseline), action, children, ..Default::default() })
}

fn doer(by: &str) -> &str {
    match by.split_once([':', '#']) {
        Some(("press" | "view", name)) => name,
        Some(_) => "Agent",
        None if by == "user" => "You",
        None => "System",
    }
}

/// A line of the log in words for people. `None` for what only says how the system went
/// about it, since what came of that has a line of its own. Searching finds those too.
fn told(line: &str, s: &State) -> Option<String> {
    let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
    // The size of a file or the number of a screen says little here.
    let bare = |s: &str| s.rsplit_once(" (").filter(|(_, end)| end.ends_with(" B)")).map_or(s, |(s, _)| s).to_string();
    let line = line.split(" on screen ").next().unwrap_or(line);
    Some(match first {
        "result:" | "screen" | "agent" | "the" | "what" | "erasing" => return None,
        "booted" => "Started up".into(),
        "turn" => {
            let (id, how) = rest.split_once(' ')?;
            match how.split_once(": ") {
                Some(("failed", why)) => format!("Couldn't finish: {why}"),
                _ if how.starts_with("started") => {
                    let asked = s.chat.iter().find(|c| c.from == Chat::User && c.turn == id.parse().ok())?;
                    format!("Asked: {}", asked.text)
                }
                _ => return None,
            }
        }
        "wrote" => format!("Saved {}", bare(rest)),
        "deleted" => format!("Deleted {rest}"),
        "erased" => format!("Erased {} for good", rest.trim_end_matches(" from history")),
        "theme" => format!("Switched to the {rest} theme"),
        "network" => if rest.starts_with("up") { "Connected" } else { "Lost the network" }.into(),
        "rejected:" => format!("Couldn't do that: {rest}"),
        "timer" => match rest.split_once(' ')?.1 {
            how if how.starts_with("set: ") => format!("Set a timer: {}", &how[5..]),
            "cancelled" => "Stopped a timer".into(),
            _ => "A timer rang".into(),
        },
        "view" => match rest.split(" on screen ").next()?.rsplit_once(' ')? {
            (name, "saved") => format!("Saved the screen {name}"),
            (name, "deleted") => format!("Deleted the screen {name}"),
            _ => return None,
        },
        "effect" => {
            let (_, how) = rest.split_once(' ')?;
            match how.split_once(": ") {
                Some(("finished", how)) if how.starts_with("failed, ") => format!("Didn't go through: {}", &how[8..]),
                Some(("finished", "outcome unknown")) => "Was interrupted".into(),
                Some(("finished", how)) if !how.starts_with("ok") && how != "answered 200" => format!("A website {how}"),
                _ if how == "repeated" => "Sent it again".into(),
                _ => return None,
            }
        }
        _ if line.ends_with(" ticked") => return None,
        _ => match line.split_once(" went back to event ") {
            Some(("everything", _)) => "Put everything back".into(),
            Some((what, _)) => format!("Put {what} back"),
            None => line.into(),
        },
    })
}

/// What happened last, newest first, with who did it.
fn happened(s: &State) -> Vec<Node> {
    let lines = s.recent.iter().rev().filter_map(|l| l.split_once(' '));
    let mut out: Vec<Node> = vec![];
    let mut last = "";
    for (by, what) in lines.filter_map(|(by, what)| Some((doer(by), told(what.trim_start(), s)?))).take(LINES) {
        // Said once for all that it did in a row.
        let who = if by == core::mem::replace(&mut last, by) { "" } else { by };
        let who = Node::Text(alloc::boxed::Box::new(fos_ui::Text { text: who.into(), bold: Some(true), lines: 1, ..Default::default() }));
        out.extend([who, text(what, Tone::Normal)]);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_reads_like_a_diary() {
        let s = State::default();
        for (line, says) in [
            ("wrote packing (old).md (24 B)", Some("Saved packing (old).md")),
            ("view Kyoto trip saved", Some("Saved the screen Kyoto trip")),
            ("view Kyoto trip opened on screen 2", None),
            ("timer 4 set: Tea", Some("Set a timer: Tea")),
            ("turn 1 ended", None),
            ("turn 1 failed: no model", Some("Couldn't finish: no model")),
            ("effect 3 finished: failed, no route", Some("Didn't go through: no route")),
            ("effect 3 started", None),
            ("everything went back to event 9", Some("Put everything back")),
            ("Budget: pressed \"Add\", changed items", Some("Budget: pressed \"Add\", changed items")),
            ("network up, address 10.0.0.7", Some("Connected")),
            // Cut off or not from us, it can say anything.
            ("view", None),
            ("turn", None),
            ("timer é", None),
        ] {
            assert_eq!(told(line, &s).as_deref(), says, "{line}");
        }
    }
}
