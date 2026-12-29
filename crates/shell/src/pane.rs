//! What is beside what on the screen. Each pane is a page with a place of its own. The one with the
//! focus is `Shell::on`, and what is written about "the page" is about that one. To do the same for
//! another, `Shell::aside` puts it there for a moment.
use crate::{apps::Shown, ease::Ease, agent::FOOT, hand::{Glow, Lit}, travel::Travel, Intent, Keys, Page, Seat, Shell, BARE, REACH, RING, TOP};
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use fos_harness::{Command, Layout, State};
use fos_layout::{Area, Leaf, GAP, MIN_W};
use fos_ui::{Node, Rect, Scene};

/// How far one press of an arrow moves an edge.
const STEP: i32 = 40;

pub(crate) struct Pane {
    /// What the layout has here. While someone just went Home, that isn't yet what `page` is.
    pub leaf: Leaf,
    /// Where it is on the screen, how far above the bottom that ends, and whether there is room for it.
    pub slot: Rect,
    pub lift: i32,
    pub seen: bool,
    pub page: Page,
    pub fields: BTreeMap<String, String>,
    pub scroll: Ease,
    /// How far a finger pulls the page past its end.
    pub pull: Ease,
    /// Where pages were scrolled to when someone left them.
    pub left_at: Vec<(Page, i32)>,
    /// Where this page was scrolled to before it became one that is read from its end.
    pub listed: i32,
    /// Where someone was in such a page when it gave way to another one, if that wasn't its end.
    pub read_at: Option<(String, i32)>,
    /// What was pressed on it last, until that changed something.
    pub tapped_at: Option<Rect>,
    /// Someone pressed something and did nothing since. An input that asks for it gets the focus when it
    /// comes because of that, and never while someone is typing somewhere else.
    pub came: bool,
    /// How well the bar shows that says how far the page is scrolled, and since when it stood still.
    pub bar: Ease,
    pub still_ms: u64,
    /// Where to press to get to the end of a conversation.
    pub to_end: Rect,
    pub end_button: Scene,
    /// How far each box on the page that scrolls is, by its place in `Scene::scrolls`.
    pub scrolled: BTreeMap<usize, (Ease, Ease)>,
    /// What the pointer is on, and what was just pressed: how lit they are, up to 256.
    pub over: Lit,
    pub pressed: Lit,
    /// The cards an agent just changed, and how much they still glow.
    pub touched: Vec<usize>,
    pub touch: Ease,
    /// How far the page has come in since it was opened, up to 256, and from where it comes.
    pub arrived: Ease,
    pub from: i32,
    /// The last event when we last looked for changes.
    pub noticed: u64,
    /// What `drawn` shows of the light in the room, the touched cards, the scroll, the page coming
    /// in, what a keyboard covers, and the bar.
    pub look: [i32; 7],
    /// Where the parts of the page are in `drawn`.
    pub seated: Seat,
    /// The same for what is lit.
    pub lit: [Glow; 2],
    pub scene: Scene,
    /// The page `scene` was laid out for: clicks act on what was on screen.
    pub scene_page: Page,
    pub content: Rect,
    /// The app on screen, if the page is one, and what it last showed.
    pub app: Option<Shown>,
    pub tree: Node,
    /// What hands do to the maps on the page.
    pub travel: Travel,
}

impl Pane {
    pub fn new(leaf: Leaf, events: u64) -> Pane {
        let page = leaf.clone().map_or(Page::Home, Page::View);
        Pane {
            leaf,
            slot: Rect::default(),
            lift: 0,
            seen: true,
            page: page.clone(),
            fields: BTreeMap::new(),
            scroll: Ease::default(),
            pull: Ease::default(),
            left_at: Vec::new(),
            listed: 0,
            read_at: None,
            tapped_at: None,
            came: false,
            bar: Ease::default(),
            still_ms: 0,
            to_end: Rect::default(),
            end_button: Scene::default(),
            scrolled: BTreeMap::new(),
            over: Lit::default(),
            pressed: Lit::default(),
            touched: Vec::new(),
            touch: Ease::default(),
            arrived: Ease::rest(256),
            from: crate::ARRIVE,
            noticed: events,
            look: Default::default(),
            seated: Seat::default(),
            lit: Default::default(),
            scene: Scene::default(),
            scene_page: page,
            content: Rect::default(),
            app: None,
            tree: Node::Divider,
            travel: Travel::default(),
        }
    }

    /// The room that the pill needs below the page, if it's in front of this one.
    pub fn foot(&self) -> i32 {
        if self.lift == 0 { FOOT } else { 2 * BARE }
    }

    /// How much of it is covered when so much of the bottom of the screen is.
    pub fn under(&self, covered: i32) -> i32 {
        (covered - self.lift).max(0)
    }

    pub fn bottom(&self) -> i32 {
        self.slot.y + self.slot.h
    }

    /// Where the parts of the page are on the screen when it's scrolled this far, and this much of the
    /// bottom is covered. What the agent says goes above the foot, so that nothing moves away from
    /// under a hand that is about to press it.
    pub fn seat(&self, scroll: i32, covered: i32) -> Seat {
        let (Rect { x, y, h, .. }, scene) = (self.content, &self.scene);
        let by = (x, y - scroll);
        let room = h - self.foot() - covered;
        // One that would hide most of the page is a part of it like any other.
        let foot = scene.foot.filter(|f| (scene.height - f) <= room * 2 / 3).map(|f| (f, y + room - scene.height));
        Seat { by, foot, side: scene.side.map(|to| (to, y)) }
    }

    /// The content, and the light around its cards. The shadows of cards go past its sides, and the bar is at the edge.
    pub fn around_content(&self) -> Rect {
        self.slot
    }

    /// Where the page itself is, with the shadows and the lights around its cards. All that moves when it scrolls.
    pub fn column(&self) -> Rect {
        let Rect { x, w, .. } = self.content;
        // What is at its side stays where it is.
        let from = self.scene.side.map_or(x - REACH, |to| x + to);
        Rect::new(from, 0, x + w + REACH - from, i32::MAX).intersect(&self.around_content())
    }

    /// Where this part of the page was last drawn, as far as it can be seen.
    pub fn on_screen(&self, r: Rect) -> Rect {
        let edge = self.seated.end(self.look[6]).unwrap_or(i32::MAX);
        let on = self.seated.place(r).intersect(&self.content);
        // What is behind the foot can't be seen.
        if self.seated.is_foot(r) || self.seated.is_side(r) { on } else { Rect { h: on.h.min(edge.saturating_sub(on.y)).max(0), ..on } }
    }

    /// The same, with what may stand out from it.
    pub fn stains(&self, r: Rect) -> Rect {
        if r.is_empty() {
            return r;
        }
        // It can reach from the side into the rest.
        if let Some((to, _)) = self.seated.side.filter(|(to, _)| r.x < *to && r.x + r.w > *to) {
            return self.stains(Rect { w: to - r.x, ..r }).around(&self.stains(Rect { x: to, w: r.x + r.w - to, ..r }));
        }
        let mut on = self.seated.place(r);
        if self.seated.is_side(r) {
            return on.inset(-RING).intersect(&self.around_content());
        }
        // It can reach from the page into its foot.
        if let Some((f, _)) = self.seated.foot.filter(|(f, _)| r.y < *f && r.y + r.h > *f) {
            on = Rect { h: f - r.y, ..on }.around(&self.seated.place(Rect::new(r.x, f, r.w, r.y + r.h - f)));
        }
        on.inset(-RING).intersect(&self.around_content())
    }
}

/// A hand on an edge: which one, what the layout was, and how far it went since. The system hears
/// of it once it lets go.
pub(crate) struct Pulled {
    edge: usize,
    before: Layout,
    from: (i32, i32),
    by: (i32, i32),
}

/// What is on the screen besides the pane with the focus.
pub(crate) struct Panes {
    pub layout: Layout,
    pub others: Vec<Pane>,
    pub edges: Vec<fos_layout::Edge>,
    /// Whether `Shell::on` is one of the others for a moment, so what is around the page isn't there.
    pub aside: bool,
    /// What we last saw the system have, and what we told it since: a layout and what has the focus.
    heard: (Layout, Leaf),
    told: Vec<(Layout, Leaf)>,
    /// What someone pressed in a pane that the system has to hear of first.
    then: Vec<Intent>,
    pulled: Option<Pulled>,
    /// The edge that the pointer is on.
    pub over: Option<usize>,
    /// Which edge is lit in `drawn`.
    pub lit_was: Option<usize>,
    /// Where all panes were when they were last put there.
    placed: Rect,
}

impl Panes {
    pub fn new(layout: Layout, on: &Leaf, events: u64) -> Panes {
        let mut panes = Panes {
            layout: layout.clone(),
            others: Vec::new(),
            edges: Vec::new(),
            aside: false,
            heard: (layout, on.clone()),
            told: Vec::new(),
            then: Vec::new(),
            pulled: None,
            over: None,
            lit_was: None,
            placed: Rect::default(),
        };
        panes.complete(on, events);
        panes
    }

    /// Make those that are in the layout and not here yet.
    fn complete(&mut self, on: &Leaf, events: u64) {
        for leaf in self.layout.leaves() {
            if leaf != on.as_deref() && !self.others.iter().any(|p| p.leaf.as_deref() == leaf) {
                self.others.push(Pane::new(leaf.map(String::from), events));
            }
        }
    }

    /// The edge that a hand is on, or the pointer.
    pub fn lit(&self) -> Option<usize> {
        self.pulled.as_ref().map(|p| p.edge).or(self.over)
    }
}

fn area(r: Rect) -> Area {
    Area { x: r.x, y: r.y, w: r.w, h: r.h }
}
pub(crate) fn rect(a: Area) -> Rect {
    Rect::new(a.x, a.y, a.w, a.h)
}

impl Shell {
    /// Do something as if this other pane had the page. It has no focus, so no keys are for it.
    pub(crate) fn aside<R>(&mut self, i: usize, does: impl FnOnce(&mut Self) -> R) -> R {
        let keys = core::mem::replace(&mut self.keys, Keys::Gone(0));
        core::mem::swap(&mut self.on, &mut self.panes.others[i]);
        self.panes.aside = true;
        let out = does(self);
        self.panes.aside = false;
        core::mem::swap(&mut self.on, &mut self.panes.others[i]);
        self.keys = keys;
        out
    }

    /// The same for every other one that can be seen.
    pub(crate) fn asides(&mut self, mut does: impl FnMut(&mut Self)) {
        for i in 0..self.panes.others.len() {
            if self.panes.others[i].seen {
                self.aside(i, &mut does);
            }
        }
    }

    /// All panes on the screen.
    pub(crate) fn all_seen(&self) -> impl Iterator<Item = &Pane> {
        core::iter::once(&self.on).chain(self.panes.others.iter().filter(|p| p.seen))
    }

    /// Where all of them go together.
    fn room(&self) -> Rect {
        let size = self.wall.1 .0;
        Rect::new(0, TOP, size.w, size.h - TOP)
    }

    /// Give every pane its place. If there isn't room for all, only the one with the focus is there.
    pub(crate) fn arrange(&mut self, full: Rect) {
        let room = Rect::new(0, TOP, full.w, full.h - TOP);
        let placed = self.panes.layout.place(area(room));
        let mut moved = core::mem::replace(&mut self.panes.placed, room) != room;
        for (i, pane) in core::iter::once(&mut self.on).chain(&mut self.panes.others).enumerate() {
            let at = placed.as_ref().and_then(|p| p.panes.iter().find(|(leaf, _)| *leaf == pane.leaf)).map(|(_, a)| rect(*a));
            let (slot, seen) = match at {
                Some(slot) => (slot, true),
                None => (room, i == 0),
            };
            moved |= (pane.slot, pane.seen) != (slot, seen);
            (pane.slot, pane.seen, pane.lift) = (slot, seen, full.h - slot.y - slot.h);
        }
        self.panes.edges = placed.map_or(Vec::new(), |p| p.edges);
        if moved {
            self.stale = self.stale.around(&room);
        }
    }

    /// Follow what the system has beside each other, unless it only has it from us.
    pub(crate) fn follow_layout(&mut self, state: &State) {
        let (now, opened) = ((state.layout_on(self.screen), state.open_on(self.screen).map(String::from)), crate::opened_at(state, self.screen));
        let reopened = core::mem::replace(&mut self.seen_open, opened) != opened;
        if !reopened && now == self.panes.heard {
            return;
        }
        self.panes.heard = now.clone();
        if let Some(i) = self.panes.told.iter().position(|t| *t == now) {
            self.panes.told.drain(..=i);
            return;
        }
        (self.panes.told, self.panes.pulled) = (Vec::new(), None);
        let (layout, open) = now;
        self.panes.layout = layout;
        let turned = self.on.leaf != open;
        if turned {
            if let Some(i) = self.panes.others.iter().position(|p| p.leaf == open) {
                self.swap(i);
            } else if self.panes.layout.has(self.on.leaf.as_deref()) {
                // It stays, and the new one is another.
                self.panes.others.push(Pane::new(open.clone(), state.events));
                self.swap(self.panes.others.len() - 1);
            }
        }
        self.on.leaf = open.clone();
        self.complete(state);
        if reopened || turned {
            match open {
                Some(v) => self.led_to(Page::View(v)),
                None if matches!(self.on.page, Page::View(_)) => self.led_to(Page::Home),
                None => {}
            }
        }
    }

    /// Have a pane for everything in the layout, and no others.
    fn complete(&mut self, state: &State) {
        let gone = |s: &Self| s.panes.others.iter().position(|p| p.leaf == s.on.leaf || !s.panes.layout.has(p.leaf.as_deref()));
        while let Some(i) = gone(self) {
            self.aside(i, |s| s.leaves_maps());
            let pane = self.panes.others.remove(i);
            self.on.travel.inherit(pane.travel);
        }
        self.panes.complete(&self.on.leaf, state.events);
    }

    /// The focus goes to this one. What a hand was doing on the other is over.
    fn swap(&mut self, i: usize) {
        self.let_go();
        self.lets_go_of_page();
        (self.held, self.clicked, self.on.came) = (None, None, false);
        self.on.pressed.much.aim(0);
        self.on.over.much.aim(0);
        core::mem::swap(&mut self.on, &mut self.panes.others[i]);
        // The one that lost it has no caret any more, and what both can be asked for is new.
        (self.on.travel.moved, self.panes.others[i].travel.moved) = (true, true);
        self.stale = self.stale.around(&self.room());
    }

    /// Someone goes to this one, which the system hears of through `left`.
    pub(crate) fn turn_to(&mut self, i: usize) {
        self.swap(i);
        self.keys = if !self.prompt.is_empty() && self.keys != Keys::Prompt {
            Keys::Gone(0)
        } else if self.prompt.is_empty() && self.on.app.as_ref().is_some_and(Shown::wants_keys) {
            Keys::App
        } else {
            Keys::Prompt
        };
    }

    pub(crate) fn turn_to_leaf(&mut self, leaf: Option<&str>) -> bool {
        let at = self.panes.others.iter().position(|p| p.leaf.as_deref() == leaf);
        at.map(|i| self.turn_to(i)).is_some()
    }

    /// The next one, in the order of the layout.
    pub(crate) fn next_pane(&mut self) {
        let next = {
            let all = self.panes.layout.leaves();
            let at = all.iter().position(|l| *l == self.on.leaf.as_deref()).unwrap_or(0);
            all[(at + 1) % all.len()].map(String::from)
        };
        self.turn_to_leaf(next.as_deref());
    }

    /// Which other pane is here, if nothing is in front of it.
    fn other_at(&self, x: i32, y: i32) -> Option<usize> {
        if self.agent.is_open() || self.agent.covers(x, y) {
            return None;
        }
        self.panes.others.iter().position(|p| p.seen && p.slot.contains(x, y))
    }

    /// A press begins here, so this is the pane that someone uses now.
    pub(crate) fn turn_here(&mut self, x: i32, y: i32) {
        if let Some(i) = self.other_at(x, y) {
            self.turn_to(i);
        }
    }

    /// Do something to what is under the pointer, whether it has the focus or not. A finger has given it that already.
    pub(crate) fn under_hand<R>(&mut self, x: i32, y: i32, does: impl FnOnce(&mut Self) -> R) -> R {
        match self.other_at(x, y).filter(|_| self.finger_at().is_none()) {
            Some(i) => self.aside(i, does),
            None => does(self),
        }
    }

    /// Whether another fits beside what has the focus, and then below it instead of right of it.
    fn way_to_split(&self) -> Option<bool> {
        let below = self.on.slot.w < 2 * MIN_W + GAP || self.on.slot.w < self.on.slot.h;
        [below, !below].into_iter().find(|down| {
            // What is in it doesn't matter for its size, but it can't be there already.
            let fits = |l: Layout| l.place(area(self.room())).is_some();
            self.panes.layout.beside(self.on.leaf.as_deref(), Some("\0".into()), *down).is_ok_and(fits)
        })
    }

    pub(crate) fn can_split(&self) -> bool {
        self.on.leaf.is_some() && matches!(self.on.page, Page::View(_)) && !self.panes.layout.has(None) && self.way_to_split().is_some()
    }

    /// Put something beside what has the focus, and go there. One that is on the screen already stays where it is.
    pub(crate) fn split(&mut self, new: Leaf, state: &State) {
        if new == self.on.leaf || self.turn_to_leaf(new.as_deref()) {
            return;
        }
        let Some(layout) = self.way_to_split().and_then(|down| self.panes.layout.beside(self.on.leaf.as_deref(), new.clone(), down).ok()) else {
            return self.notify("There's no room here for another one.".into());
        };
        self.panes.layout = layout;
        self.complete(state);
        self.turn_to_leaf(new.as_deref());
    }

    /// The pane with the focus goes, and its neighbour gets the room.
    pub(crate) fn close_pane(&mut self) {
        let leaf = self.on.leaf.clone();
        let next = {
            let all = self.panes.layout.leaves();
            let at = all.iter().position(|l| *l == leaf.as_deref()).unwrap_or(0);
            all.get(if at > 0 { at - 1 } else { 1 }).map(|l| l.map(String::from))
        };
        if let (Some(next), Some(layout)) = (next, self.panes.layout.without(leaf.as_deref())) {
            self.panes.layout = layout;
            self.turn_to_leaf(next.as_deref());
            self.panes.others.retain(|p| p.leaf != leaf);
        }
    }

    /// What the system has to hear about where things are, if it hasn't yet.
    fn news_of_layout(&mut self) -> Option<Intent> {
        let now = (self.panes.layout.clone(), self.on.leaf.clone());
        if self.panes.pulled.is_some() || *self.panes.told.last().unwrap_or(&self.panes.heard) == now {
            return None;
        }
        self.panes.told.push(now.clone());
        let (layout, leaf) = now;
        Some(Intent::User(Command::LayoutSet { layout, focus: Some(leaf.unwrap_or_default()), screen: None }))
    }

    /// Whether it has heard of all that, as far as we know.
    pub(crate) fn is_laid_out(&self) -> bool {
        self.panes.told.is_empty() && self.panes.heard.0 == self.panes.layout && self.panes.heard.1 == self.on.leaf
    }

    /// What someone just asked for, or what has to come before that: a press in another pane is about
    /// that one, so the system first has to know that they went there.
    pub(crate) fn in_order(&mut self, asked: Option<Intent>) -> Option<Intent> {
        let asked = asked?;
        let first = self.news_of_layout();
        if first.is_none() && self.panes.then.is_empty() {
            return Some(asked);
        }
        self.panes.then.push(asked);
        first
    }

    /// The next of what has to be said, for `left`.
    pub(crate) fn unsaid(&mut self) -> Option<Intent> {
        if !self.panes.then.is_empty() {
            return Some(self.panes.then.remove(0));
        }
        self.news_of_layout()
    }

    /// On another machine, or on the same one after it was away, nobody knows what we said.
    pub(crate) fn forget_told(&mut self) {
        self.panes.told.clear();
    }

    pub(crate) fn edge_at(&self, x: i32, y: i32) -> Option<usize> {
        if self.agent.is_open() || self.agent.covers(x, y) {
            return None;
        }
        self.panes.edges.iter().position(|e| rect(e.area).contains(x, y))
    }

    /// A hand takes hold of an edge, if there is one here.
    pub(crate) fn takes_edge(&mut self, x: i32, y: i32) -> bool {
        self.panes.pulled = self.edge_at(x, y).map(|edge| Pulled { edge, before: self.panes.layout.clone(), from: (x, y), by: (0, 0) });
        self.panes.pulled.is_some()
    }

    fn pull_edge(&mut self, by: impl FnOnce(&Pulled) -> (i32, i32)) -> bool {
        let room = area(self.room());
        let Some(p) = &mut self.panes.pulled else { return false };
        p.by = by(p);
        let along = if self.panes.edges.get(p.edge).is_some_and(|e| e.down) { p.by.1 } else { p.by.0 };
        self.panes.layout = p.before.drag(p.edge, along, room);
        self.on.travel.moved = true;
        self.hand.pushed = true;
        true
    }

    /// It's here now. True if it holds one.
    pub(crate) fn drags_edge(&mut self, x: i32, y: i32) -> bool {
        self.pull_edge(|p| (x.saturating_sub(p.from.0), y.saturating_sub(p.from.1)))
    }

    /// A finger scrolls by this much, which takes the edge along the other way.
    pub(crate) fn pans_edge(&mut self, dx: i32, dy: i32) -> bool {
        self.pull_edge(|p| (p.by.0.saturating_sub(dx), p.by.1.saturating_sub(dy)))
    }

    pub(crate) fn drops_edge(&mut self) -> bool {
        self.panes.pulled.take().is_some()
    }

    /// An arrow moves the edge that has the focus.
    pub(crate) fn step_edge(&mut self, edge: usize, (dx, dy): (i32, i32)) {
        if let Some(e) = self.panes.edges.get(edge) {
            let by = if e.down { dy } else { dx } * STEP;
            self.panes.layout = self.panes.layout.drag(edge, by, area(self.room()));
            self.on.travel.moved = true;
        }
    }

    /// What the edge lies between, for someone who can't see it.
    pub(crate) fn name_of_edge(&self, edge: usize) -> String {
        let way = if self.panes.edges.get(edge).is_some_and(|e| e.down) { "up and down" } else { "left and right" };
        alloc::format!("Edge {} between panes, which the arrow keys move {way}", edge + 1)
    }

    /// How many steps back there are in all panes, with one for closing each of them.
    pub(crate) fn steps_back(&self) -> usize {
        let deep = |p: &Pane| match p.page {
            Page::Home => 0,
            Page::Show(_) => 2,
            _ => 1,
        };
        deep(&self.on) + self.panes.others.iter().map(|p| deep(p) + 1).sum::<usize>()
    }
}
