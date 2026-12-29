//! What a pointer or a finger does: what lies under it, how that lights up, and a
//! press that only counts if it ends where it began.
use crate::{agent::Touch, ease::Ease, large, thing::{Thing, Things}, Intent, Keys, Own, Page, Shell, PAD, RING, TOP};
use alloc::string::{String, ToString};
use fos_harness::{State, Tour};
use fos_ui::{Rect, Target};

/// A finger that stays this long wants to press, and not to scroll.
const STAYS_MS: u64 = 60;
/// After this long without another push, the next one is another movement, for what is under it by then.
const ONE_MS: u64 = 300;
/// After this long without another push, the end of a page gives way once more.
const QUIET_MS: u64 = 150;
/// How far a page that hits its end goes past that.
const BOUNCE: i32 = 40;
/// A finger that comes down this soon after the page moved by itself catches it, and presses nothing.
const CATCH_MS: u64 = 50;
/// What a finger set in motion goes on without it, and this long after the last of that it's over.
const GOES_ON_MS: u64 = 120;
/// A hand that shakes this much still means the same place.
const SHAKES: i32 = 6;

/// What something to press is a part of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum On {
    #[default]
    Page,
    /// The line at the top.
    Line,
    Agent,
    /// The round button in the pill, which may be on its way to another place.
    Round,
}

/// Something that is lit up, and how much.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lit {
    pub on: On,
    pub rect: Rect,
    pub radius: i32,
    pub much: Ease,
}

/// How that looks right now: how much of the light there is, up to 256.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Glow {
    pub on: On,
    pub rect: Rect,
    pub radius: i32,
    pub much: i32,
}

impl Lit {
    pub fn glow(&self, most: i32) -> Glow {
        let much = self.much.get() * most / 256;
        if much == 0 { Glow::default() } else { Glow { on: self.on, rect: self.rect, radius: self.radius, much } }
    }
}

/// What a press would do.
#[derive(Clone, PartialEq)]
pub(crate) enum Aim {
    Page(Thing),
    /// To this page.
    Back(Page),
    Theme,
    Settle,
    Split,
    End,
    Agent(Touch),
}

impl Aim {
    /// Whether it's the one that this began on.
    fn still(&self, began: &Aim) -> bool {
        match (self, began) {
            (Aim::Page(now), Aim::Page(began)) => began.still(now),
            _ => self == began,
        }
    }
}

/// What a finger is on. Text to type in, a picture, or nothing at all don't wait for it to let go.
pub(crate) enum Under {
    Aim(Aim),
    Other(Option<Thing>),
}

/// What someone scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scrolls {
    /// By its place in `Scene::scrolls`.
    Box(usize),
    /// The page, or the conversation in front of it.
    Page,
}

/// How something comes to its new place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    /// With the hand, as under a finger or by a touchpad.
    AtOnce,
    /// In one smooth movement, because a wheel and a key only say how far.
    Glide,
}

/// What a finger threw goes on by itself, ever slower.
#[derive(Clone, Copy, Debug)]
struct Fling {
    at: (i32, i32),
    /// Pixels in a millisecond, and what is left of one, in 1/65536.
    speed: [i64; 2],
    left: [i64; 2],
}

/// Slower than this, it stands still. And nobody is faster than that, in pixels in a second.
const CRAWLS: i64 = 65536 / 50;
const FASTEST: i32 = 20_000;

impl Fling {
    /// How far it goes in this time.
    fn step(&mut self, ms: u64) -> (i32, i32) {
        for _ in 0..ms.min(100) {
            for (speed, left) in self.speed.iter_mut().zip(&mut self.left) {
                // As much as on a phone.
                *speed -= *speed / 500;
                *left += *speed;
            }
        }
        let [dx, dy] = self.left.each_mut().map(|left| {
            let whole = *left / 65536;
            *left -= whole * 65536;
            whole as i32
        });
        (dx, dy)
    }
    fn rests(&self) -> bool {
        self.speed.iter().all(|v| v.abs() < CRAWLS)
    }
}

/// A finger that came down on something of the agent's that goes away with a swipe down.
enum Swipe {
    /// Which way the finger goes isn't known yet.
    May(Away),
    /// It takes that along.
    Holds(Away),
    /// It let go, and for this long the way it still had to go isn't for the page.
    Over(u64),
}

enum Away {
    /// The open conversation.
    Talk,
    /// What is said above the pill, and what that was then.
    Said(Told),
}

/// The words of the agent or of a notice, the step of the tour, and whether it's a question.
type Told = (String, Option<Tour>, bool);

/// What a hand is doing.
#[derive(Default)]
pub(crate) struct Hand {
    /// What it scrolls across and down. A movement stays with what it began on, whatever comes under
    /// the hand on the way.
    scrolls: [Option<Scrolls>; 2],
    /// Where that is.
    scrolls_from: (i32, i32),
    fling: Option<Fling>,
    /// Something moved at once, and wasn't drawn there yet.
    pub(crate) pushed: bool,
    /// What the button of the mouse is held down on, and where that began.
    holds: Option<(Aim, (i32, i32))>,
    /// Where a finger is on the glass, and for how long it has stayed there.
    finger: Option<((i32, i32), u64)>,
    /// What that came down on, until its tap comes.
    pub(crate) began: Option<Under>,
    swipe: Option<Swipe>,
    /// How far it pulls past the end of the page.
    past: i32,
    /// The page has hit its end, and what still pushes it there doesn't count.
    bounced: bool,
    quiet_ms: u64,
    /// For how long what a finger set in motion still counts as moving.
    moving_ms: u64,
    /// The finger only came down to stop that.
    pub(crate) caught: bool,
}

/// How far a page follows a hand that pulls it this much past its end, on a screen this high.
fn gives(past: i32, high: i32) -> i32 {
    let (x, h) = (past.unsigned_abs() as i64 * 55, high.max(1) as i64);
    (x * h / (100 * h + x)) as i32 * past.signum()
}

impl Shell {
    /// What a press here is for, if it can still be taken back. Text and pictures answer at once.
    pub(crate) fn aim(&self, x: i32, y: i32) -> Option<(Aim, Lit)> {
        let lit = |on, rect, radius| Lit { on, rect, radius, much: Ease::default() };
        if self.panes.aside {
            // What isn't on the page is for the pane with the focus.
            return if self.agent.is_open() || self.agent.covers(x, y) { None } else { self.aim_on_page(x, y) };
        }
        if self.agent.is_open() || self.agent.covers(x, y) {
            let Some((rect, touch)) = self.agent.button_at(x, y) else {
                let (rect, touch) = self.agent.bubble(x, y)?;
                return Some((Aim::Agent(touch), lit(On::Agent, rect, 20)));
            };
            let rect = touch.shape(rect);
            let on = if matches!(touch, Touch::Send | Touch::Stop(_) | Touch::Switch) { On::Round } else { On::Agent };
            return Some((Aim::Agent(touch), lit(on, rect, rect.h / 2)));
        }
        if let Some((page, _)) = self.above().filter(|_| self.back.contains(x, y)) {
            return Some((Aim::Back(page), lit(On::Line, self.back_shape(), 16)));
        }
        if self.sky.contains(x, y) {
            return Some((Aim::Theme, lit(On::Line, self.sky_shape(), 16)));
        }
        if self.settle.contains(x, y) {
            return Some((Aim::Settle, lit(On::Line, self.settle_shape(), 16)));
        }
        if self.split.contains(x, y) {
            return Some((Aim::Split, lit(On::Line, self.split_shape(), 16)));
        }
        if self.on.to_end.contains(x, y) {
            return Some((Aim::End, lit(On::Line, self.on.to_end, crate::END_W / 2)));
        }
        self.aim_on_page(x, y)
    }

    fn aim_on_page(&self, x: i32, y: i32) -> Option<(Aim, Lit)> {
        if !self.on.content.contains(x, y) {
            return None;
        }
        let (x, y) = self.on_page(x, y);
        let i = self.hit_at(x, y)?;
        let lit = |on, rect, radius| Lit { on, rect, radius, much: Ease::default() };
        let hit = &self.on.scene.hits[i];
        match &hit.target {
            Target::Button { .. } | Target::Zoom { .. } => Some((Aim::Page(Things::of(&self.on.scene).get(i)?), lit(On::Page, hit.rect, hit.radius))),
            _ => None,
        }
    }

    pub(crate) fn back_shape(&self) -> Rect {
        Rect::new(PAD - 12, 8, (self.back.w - PAD + 8).max(0), 32)
    }
    pub(crate) fn sky_shape(&self) -> Rect {
        Rect::new(self.sky.x + self.sky.w - 38, 8, 32, 32)
    }
    pub(crate) fn settle_shape(&self) -> Rect {
        Rect::new(self.settle.x - 12, 8, self.settle.w + 24, TOP - 16)
    }

    pub(crate) fn split_shape(&self) -> Rect {
        if self.others.is_empty() { Rect::new(self.split.x + (self.split.w - 32) / 2, 8, 32, 32) } else { Rect { y: 8, h: 32, ..self.split } }
    }

    /// The button of the mouse went down. What it's on lights up, and waits for it to come up again.
    pub fn down(&mut self, x: i32, y: i32, state: &State) -> Option<Intent> {
        self.sync(state);
        (self.hand.caught, self.hand.began, self.hand.fling) = (false, None, None);
        if self.takes_edge(x, y) {
            return None;
        }
        self.turn_here(x, y);
        let asked = self.presses(x, y, state);
        self.in_order(asked)
    }

    fn presses(&mut self, x: i32, y: i32, state: &State) -> Option<Intent> {
        let Some((aim, lit)) = self.aim(x, y) else {
            return if self.takes_map(x, y) { None } else { self.land(x, y, state) };
        };
        self.clicked = None;
        self.let_go();
        self.held = self.scrolls_at(x, y).last().map(|n| (n, (x, y))).filter(|_| lit.on == On::Page);
        self.on.pressed = Lit { much: Ease::rest(256), ..lit };
        self.hand.holds = Some((aim, (x, y)));
        None
    }

    /// It came up again. Elsewhere, nothing happens, because someone thought better of it.
    pub fn up(&mut self, x: i32, y: i32, state: &State) -> Option<Intent> {
        self.let_go();
        if self.drops_edge() {
            return None;
        }
        // A map that wasn't pulled along was pressed.
        if let Some(pulled) = self.drops_map() {
            return if pulled { None } else { self.click(x, y, state) };
        }
        let (aim, _) = self.hand.holds.take()?;
        self.on.pressed.much.aim(0);
        self.sync(state);
        self.aim(x, y).filter(|(now, _)| now.still(&aim)).and_then(|_| self.click(x, y, state))
    }

    /// The pointer moves while a button is held. True if that is all there is to it.
    pub(crate) fn holding(&mut self, x: i32, y: i32) -> bool {
        let Some((aim, from)) = &self.hand.holds else { return false };
        let far = (x.saturating_sub(from.0)).saturating_abs().max(y.saturating_sub(from.1).saturating_abs());
        // What is in a box that scrolls goes along with the hand, and then it isn't a press.
        if self.held.is_some() && far > SHAKES {
            self.hand.holds = None;
            self.on.pressed.much.aim(0);
            return false;
        }
        let still = self.aim(x, y).is_some_and(|(now, _)| now.still(aim));
        self.on.pressed.much.aim(if still { 256 } else { 0 });
        true
    }

    /// The page was drawn anew during a press. What lights up is still what is pressed, wherever that is now.
    pub(crate) fn press_goes_along(&mut self) {
        let Some((aim, (x, y))) = self.hand.holds.as_ref().filter(|_| !self.panes.aside) else { return };
        if let Some((_, lit)) = self.aim(*x, *y).filter(|(now, _)| now.still(aim)) {
            self.on.pressed = Lit { much: self.on.pressed.much, ..lit };
        }
    }

    /// A finger is on the glass here, or no longer. A tap comes as a click after that.
    pub fn finger(&mut self, at: Option<(i32, i32)>) {
        self.let_go();
        self.drops_edge();
        if let Some((x, y)) = at.filter(|(x, y)| !self.takes_edge(*x, *y)) {
            self.turn_here(x, y);
        }
        self.hand.finger = at.map(|at| (at, 0));
        self.stops_map(at.is_some());
        if at.is_some() {
            self.hand.caught = self.hand.moving_ms > 0;
            (self.hand.fling, self.hand.scrolls) = (None, [None; 2]);
            self.hand.began = at.map(|(x, y)| self.under(x, y));
            self.agent.let_go();
            self.hand.swipe = at.and_then(|(x, y)| match self.agent.is_open() {
                // On words that still scrolled, it only stops them.
                true => (self.agent.closes(x, y) && !self.hand.caught).then_some(Away::Talk),
                false => self.agent.bubble(x, y).and_then(|_| self.told()).map(Away::Said),
            }).map(Swipe::May);
        } else {
            self.hand.swipe = match self.hand.swipe.take() {
                Some(Swipe::Holds(what)) => {
                    match (self.agent.let_go(), what) {
                        (true, Away::Talk) => self.agent.set_open(false),
                        (true, Away::Said(told)) => self.wave_off(told),
                        (false, _) => {}
                    }
                    Some(Swipe::Over(GOES_ON_MS))
                }
                Some(Swipe::May(_)) => None,
                over => over,
            };
            // Now what it held may go back to where it ends.
            self.hand.past = 0;
            self.on.pull.aim(0);
            self.agent.pull.aim(0);
            self.on.pressed.much.aim(0);
        }
    }

    /// What is said above the pill, if something is.
    fn told(&self) -> Option<Told> {
        let (words, hints) = self.agent.told()?;
        Some((words.to_string(), self.hinted.filter(|_| hints), self.asks && hints))
    }

    /// Put away what a finger took hold of, unless something else is said there by now.
    fn wave_off(&mut self, (words, tour, asked): Told) {
        let Some((now, step, asks)) = self.told() else { return };
        // An answer that is still coming got longer in the meantime.
        if (step, asks) != (tour, asked) || now != words && (words.is_empty() || !now.starts_with(&words)) {
            return;
        }
        self.waved = step.or(self.waved);
        // Work waits for the answer, and this is one.
        self.skips = asks;
        // A notice is in front of what the agent said, which still has to be read.
        if self.notice.take().is_none() {
            self.agent.wave_off();
        }
    }

    /// A finger moves. True if that is for what it came down on of the agent's: down takes that along,
    /// and any other way is for what scrolls.
    pub(crate) fn swipes(&mut self, dy: i32) -> bool {
        self.hand.swipe = match self.hand.swipe.take() {
            Some(Swipe::May(what)) if dy > 0 => Some(Swipe::Holds(what)),
            Some(Swipe::May(_)) | None => return false,
            Some(Swipe::Over(_)) => Some(Swipe::Over(GOES_ON_MS)),
            holds => holds,
        };
        if matches!(self.hand.swipe, Some(Swipe::Holds(_))) {
            self.agent.sink(dy);
        }
        true
    }

    /// Where the finger that is on the glass came down.
    pub(crate) fn finger_at(&self) -> Option<(i32, i32)> {
        self.hand.finger.map(|(at, _)| at)
    }

    /// Whether a finger that came down here before it tapped did so on what is here now.
    pub(crate) fn tapped(&mut self, x: i32, y: i32) -> bool {
        let Some(began) = self.hand.began.take() else { return true };
        match (began, self.under(x, y)) {
            (Under::Aim(began), Under::Aim(now)) => now.still(&began),
            (Under::Other(began), Under::Other(now)) => match (began, now) {
                (Some(began), Some(now)) => began.here(&now),
                (began, now) => began.is_none() && now.is_none(),
            },
            _ => false,
        }
    }

    fn under(&self, x: i32, y: i32) -> Under {
        if let Some((aim, _)) = self.aim(x, y) {
            return Under::Aim(aim);
        }
        let on_page = !self.agent.is_open() && !self.agent.covers(x, y) && self.on.content.contains(x, y);
        let (x, y) = self.on_page(x, y);
        Under::Other(self.hit_at(x, y).filter(|_| on_page).and_then(|i| Things::of(&self.on.scene).get(i)))
    }

    /// The finger moves something, so it isn't for what is under it.
    pub(crate) fn slides(&mut self) {
        if let Some((_, ms)) = &mut self.hand.finger {
            *ms = STAYS_MS;
            self.hand.began = None;
            self.on.pressed.much.aim(0);
        }
    }

    /// Time passes for a hand. True if something lights up now.
    pub(crate) fn wait(&mut self, ms: u64) -> bool {
        self.hand.quiet_ms = self.hand.quiet_ms.saturating_add(ms);
        self.hand.bounced &= self.hand.quiet_ms < QUIET_MS;
        if self.hand.quiet_ms > ONE_MS && self.hand.finger.is_none() {
            self.hand.scrolls = [None; 2];
        }
        self.hand.moving_ms = self.hand.moving_ms.saturating_sub(ms);
        if let Some(Swipe::Over(left)) = &mut self.hand.swipe {
            *left = left.saturating_sub(ms);
            if *left == 0 {
                self.hand.swipe = None;
            }
        }
        let Some((at, stayed)) = self.hand.finger.as_mut().filter(|(_, stayed)| *stayed < STAYS_MS) else { return false };
        *stayed += ms;
        if *stayed < STAYS_MS {
            return false;
        }
        let (x, y) = *at;
        if self.hand.caught {
            return false;
        }
        let Some((_, lit)) = self.aim(x, y) else { return false };
        self.on.pressed = Lit { much: Ease::rest(256), ..lit };
        true
    }

    /// Light up what the pointer is on, if it can be pressed.
    pub(crate) fn look_under(&mut self) {
        if !self.panes.aside {
            let edge = self.pointer.and_then(|(x, y)| self.edge_at(x, y));
            if core::mem::replace(&mut self.panes.over, edge) != edge {
                self.hand.pushed = true;
            }
        }
        let on = self.pointer.and_then(|(x, y)| Some((self.aim(x, y)?.1, (x, y))));
        // Here, beside it doesn't count.
        let on = on.filter(|(lit, (x, y))| lit.on != On::Page || lit.rect.contains(self.on_page(*x, *y).0, self.on_page(*x, *y).1));
        match on {
            Some((lit, _)) => {
                if (self.on.over.on, self.on.over.rect) != (lit.on, lit.rect) {
                    self.on.over = lit;
                }
                self.on.over.much.aim(256);
            }
            None => self.on.over.much.aim(0),
        }
    }

    /// A finger let go here while it moved this fast, in pixels in a second.
    pub fn fling(&mut self, x: i32, y: i32, vx: i32, vy: i32) {
        let speed = [vx, vy].map(|v| v.clamp(-FASTEST, FASTEST) as i64 * 65536 / 1000);
        self.hand.fling = Some(Fling { at: (x, y), speed, left: [0; 2] });
    }

    /// What was thrown goes on, for as long as it can.
    pub(crate) fn flies(&mut self, ms: u64) {
        let Some(mut f) = self.hand.fling.take() else { return };
        let (dx, dy) = f.step(ms);
        self.scrolls(f.at.0, f.at.1, (dx, dy), How::AtOnce);
        // A box has no more to give at its end.
        for (way, on) in self.hand.scrolls.into_iter().enumerate() {
            let to = f.speed[way].signum() as i32;
            if matches!(on, Some(Scrolls::Box(n)) if !self.can_scroll(n, if way == 0 { (to, 0) } else { (0, to) })) {
                f.speed[way] = 0;
            }
        }
        self.hand.fling = Some(f).filter(|f| !f.rests() && !self.hand.bounced);
    }

    /// A hand does something else with it now.
    pub(crate) fn stops_flying(&mut self) {
        self.hand.fling = None;
    }

    /// The next thing that moves is another one.
    pub(crate) fn lets_go_of_page(&mut self) {
        (self.hand.fling, self.hand.scrolls) = (None, [None; 2]);
    }

    /// Move what is here by this much. What can't go that way when a movement begins leaves it to what is around it.
    pub(crate) fn scrolls(&mut self, x: i32, y: i32, (dx, dy): (i32, i32), how: How) {
        self.hand.pushed = true;
        // What is scrolled goes up when the finger goes down.
        if how == How::AtOnce && self.swipes(dy.saturating_neg()) {
            return;
        }
        if self.pans_map(x, y, dx, dy) {
            return;
        }
        // Only a finger that came down on the timeline moves it. What goes on after it let go doesn't.
        if let Some(from) = self.finger_at().filter(|_| dx != 0) {
            if self.sliding.is_some() || self.grab(from.0, from.1) {
                self.history.pull(dx.saturating_neg());
                self.on.travel.moved = true;
                return;
            }
        }
        // Nobody moves two fingers in a straight line. A finger's way is decided before it comes here.
        let mostly = |a: i32, b: i32| self.finger_at().is_some() || a.unsigned_abs() >= b.unsigned_abs() / 2;
        let (dx, dy) = (if mostly(dx, dy) { dx } else { 0 }, if mostly(dy, dx) { dy } else { 0 });
        self.hand.quiet_ms = 0;
        let from = self.hand.scrolls_from;
        if (x - from.0).abs().max((y - from.1).abs()) > SHAKES {
            (self.hand.scrolls, self.hand.scrolls_from) = ([None; 2], (x, y));
        }
        for (way, by) in [(dx, 0), (0, dy)].into_iter().enumerate().filter(|(_, by)| *by != (0, 0)) {
            if way == 0 && self.agent.pan_pages(x, y, dx) {
                continue;
            }
            let on = self.hand.scrolls[way].filter(|on| *on == Scrolls::Page || !self.agent.is_open()).unwrap_or_else(|| {
                let boxes = self.scrolls_at(x, y).rev().filter(|_| self.reaches(x, y).is_some());
                boxes.map(Scrolls::Box).find(|b| matches!(b, Scrolls::Box(n) if self.can_scroll(*n, by))).unwrap_or(Scrolls::Page)
            });
            self.hand.scrolls[way] = Some(on);
            match on {
                Scrolls::Box(n) => self.scroll_box(n, by, how),
                Scrolls::Page => self.scroll_by(by.1, how),
            }
        }
    }

    /// Move the page this far down, or the conversation while it's open.
    pub(crate) fn scroll_by(&mut self, d: i32, how: How) {
        if d == 0 {
            return;
        }
        let open = self.agent.is_open();
        let end = self.most_scroll(self.on.under(self.covered.target() + self.kept_free()));
        // The conversation begins at its end, and counts from there.
        let (scroll, pull, from, to, way, high) = if open {
            let most = self.agent.most;
            (&mut self.agent.scroll, &mut self.agent.pull, -most, 0, -1, self.on.content.h)
        } else {
            (&mut self.on.scroll, &mut self.on.pull, 0, end, 1, self.on.content.h)
        };
        let held = self.hand.finger.is_some();
        // A hand that goes back is stronger than what still glides the other way.
        if how == How::AtOnce && (scroll.target() - scroll.get()).signum() * way * d.signum() < 0 {
            *scroll = Ease::rest(scroll.get());
        }
        let was = scroll.target().saturating_mul(way);
        if how == How::AtOnce {
            let at = was.saturating_add(self.hand.past).saturating_add(d);
            let now = at.clamp(from, to);
            scroll.push((now - was) * way);
            self.hand.quiet_ms = 0;
            if now != was && !held {
                self.hand.moving_ms = CATCH_MS;
            }
            // Past its end, it follows with less and less of its heart in it.
            let past = if from == to || self.calm { 0 } else { at.saturating_sub(now).clamp(-9999, 9999) };
            if held {
                self.hand.past = past;
                *pull = Ease::rest(gives(past, high));
            } else if past == 0 {
                self.hand.bounced = false;
            } else if !core::mem::replace(&mut self.hand.bounced, true) {
                pull.push((past * 2 / 3).clamp(-BOUNCE, BOUNCE));
                pull.aim(0);
            }
        } else {
            scroll.aim(was.saturating_add(d).clamp(from, to) * way);
            self.hand.fling = None;
        }
        if end > 0 && !open {
            self.on.bar = Ease::rest(256);
            self.on.still_ms = 0;
        }
    }

    /// Whether a hand is on what the agent says, or the keyboard is on a button there.
    pub(crate) fn on_bubble(&self) -> bool {
        let at = self.pointer.into_iter().chain(self.hand.finger.map(|f| f.0)).any(|(x, y)| self.agent.bubble(x, y).is_some());
        at || !self.agent.is_open() && matches!(&self.keys, Keys::Own(Own::Agent(touch)) if self.agent.in_bubble(touch))
    }

    /// Where a light has to be drawn again when it changes.
    pub(crate) fn lights(&self, glow: Glow) -> Rect {
        match glow.on {
            On::Page => self.on.stains(glow.rect),
            On::Line => glow.rect.inset(-RING),
            // That layer sees for itself.
            On::Agent | On::Round => Rect::default(),
        }
    }

    /// What is at this place of the page, or so close that a finger meant it.
    pub(crate) fn hit_at(&self, x: i32, y: i32) -> Option<usize> {
        let hits = &self.on.scene.hits;
        hits.iter().rposition(|h| h.rect.contains(x, y)).or_else(|| {
            let far = |r: &Rect| (r.x - x).max(x - r.x - r.w + 1).max(0) + (r.y - y).max(y - r.y - r.h + 1).max(0);
            let near = hits.iter().enumerate().filter(|(_, h)| !h.rect.is_empty() && large(h.rect).contains(x, y) && !matches!(h.target, Target::Canvas { .. } | Target::Map { .. }));
            near.min_by_key(|(_, h)| far(&h.rect)).map(|(i, _)| i)
        })
    }
}
