//! Hands on a map. While one pulls it along, where it is lives here, so that it follows
//! at once. When it comes to rest, the system hears of it.
use crate::{Key, Page, Shell};
use alloc::{collections::BTreeMap, string::{String, ToString}, vec::Vec};
use fos_harness::{Command, State};
use fos_ui::{Data, FileRow, Map, Moved, Node, Spot, Target, TimerRow, View};

/// How long a map lies still before the system hears where. Someone who looks around stops all the time.
const REST_MS: u64 = 300;
/// If it takes longer than this to come true, someone else had another idea.
const LONG_MS: u64 = 5000;
/// How long after two fingers stop a map is drawn sharp.
const SHARP_MS: u64 = 120;
/// Time in which a map covers about two thirds of the way to where it's zoomed.
const ZOOM_MS: f64 = 70.0;
/// How far an arrow key pulls it, and how much closer a button brings it.
const STEP: f64 = 90.0;
const CLOSER: f64 = 1.0;
/// What a wheel does that has no page to scroll, for each pixel.
const WHEEL: f64 = 1.0 / 240.0;
/// Two pans this soon after each other are one movement, also when the finger is off the glass.
const GOES_ON_MS: u64 = 120;
/// Closer together than this is a hand that shakes.
const SHAKES: i32 = 6;

/// A map that a hand moved, and that the system doesn't have there yet.
#[derive(Clone, Debug)]
pub(crate) struct Held {
    view: View,
    /// Where it's zooming to, and around which point of it.
    to: Option<(f64, (f64, f64))>,
    still_ms: u64,
    /// How long two fingers have kept still that zoom it. Until then a sharp picture would be too much work.
    rough: Option<u64>,
    /// What the system heard, and where it had the map before.
    sent: Option<(Spot, Option<Spot>)>,
}

/// The button of the mouse went down on a map.
#[derive(Clone, Debug)]
pub(crate) struct Pulls {
    map: String,
    from: (i32, i32),
    last: (i32, i32),
    far: bool,
}

/// What hands do to the maps of a page.
#[derive(Default)]
pub(crate) struct Travel {
    held: BTreeMap<String, Held>,
    pulls: Option<Pulls>,
    /// The map that a finger moves, and how long ago that was.
    glides: Option<(String, u64)>,
    /// What the system hasn't heard yet of maps on a page that was left.
    late: Vec<Command>,
    /// Something moved since the page was laid out.
    pub(crate) moved: bool,
}

/// Live data for a page, with its maps where hands have them.
pub(crate) struct Here<'a> {
    pub live: &'a dyn Data,
    pub view: Option<&'a fos_harness::View>,
    pub travel: &'a Travel,
}

impl Data for Here<'_> {
    fn files(&self) -> Vec<FileRow> {
        self.live.files()
    }
    fn timers(&self) -> Vec<TimerRow> {
        self.live.timers()
    }
    fn file(&self, path: &str) -> Option<String> {
        self.live.file(path)
    }
    fn map(&self, map: &Map) -> Option<Moved> {
        // One that can't be moved is a picture.
        let held = self.travel.held.get(map.id()).filter(|_| !map.fixed);
        let held = held.map(|h| Moved { spot: h.view.spot(), still: h.to.is_none() && h.rough.is_none() });
        held.or_else(|| Some(Moved { spot: self.view?.moved(map)?, still: true }))
    }
}

impl Travel {
    /// Another page is gone, and what the system hasn't heard of its maps is still to be said.
    pub fn inherit(&mut self, other: Travel) {
        self.late.extend(other.late);
    }

    /// Let time pass. True if a map moved.
    pub fn step(&mut self, ms: u64, calm: bool) -> bool {
        if let Some((_, ago)) = &mut self.glides {
            *ago = ago.saturating_add(ms);
        }
        let mut moved = false;
        for h in self.held.values_mut() {
            let Some((zoom, (x, y))) = h.to else {
                h.still_ms = h.still_ms.saturating_add(ms);
                h.rough = h.rough.map(|r| r + ms);
                if h.rough.take_if(|r| *r > SHARP_MS).is_some() {
                    moved = true;
                }
                continue;
            };
            let left = zoom - h.view.zoom;
            let ms = ms.min(100) as f64;
            let by = left * ms / (ms + ZOOM_MS);
            let before = h.view.zoom;
            let there = calm || left.abs() < 0.02;
            h.view = h.view.zoomed(if there { left } else { by }, x, y);
            // It can't get closer than close.
            if there || h.view.zoom == before {
                h.to = None;
            }
            (h.still_ms, moved) = (0, true);
        }
        self.moved |= moved;
        moved
    }

    fn hold(&mut self, map: &str, view: View) -> &mut Held {
        self.moved = true;
        let h = self.held.entry(map.into()).or_insert(Held { view, to: None, still_ms: 0, rough: None, sent: None });
        // The page may have been laid out in another size since.
        (h.view.w, h.view.h, h.still_ms, h.sent) = (view.w, view.h, 0, None);
        h
    }
}

impl Shell {
    /// The map here, if nothing on it is meant.
    fn map_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.on.content.contains(x, y) || self.agent.is_open() || self.agent.covers(x, y) {
            return None;
        }
        let (x, y) = self.on_page(x, y);
        let i = self.hit_at(x, y)?;
        matches!(self.on.scene.hits[i].target, Target::Map { .. }).then_some(i)
    }

    /// The map that this is on, whatever is on it there.
    fn map_under(&self, x: i32, y: i32) -> Option<(String, View, (f64, f64))> {
        if !self.on.content.contains(x, y) || self.agent.is_open() || self.agent.covers(x, y) {
            return None;
        }
        let (x, y) = self.on_page(x, y);
        self.on.scene.hits.iter().rev().find_map(|h| match &h.target {
            Target::Map { name, view, corner, .. } if h.rect.contains(x, y) => Some((name.clone(), *view, ((x - h.rect.x + corner.0) as f64, (y - h.rect.y + corner.1) as f64))),
            _ => None,
        })
    }

    pub(crate) fn pull_map(&mut self, map: &str, view: View, dx: f64, dy: f64) {
        let h = self.on.travel.hold(map, view);
        h.to = None;
        h.view = h.view.moved(dx, dy);
    }

    fn zoom_map(&mut self, map: &str, view: View, by: f64, at: (f64, f64), at_once: bool) {
        let h = self.on.travel.hold(map, view);
        if at_once {
            (h.to, h.rough) = (None, Some(0));
            h.view = h.view.zoomed(by, at.0, at.1);
        } else {
            let from = h.to.map_or(h.view.zoom, |t| t.0);
            h.to = Some(((from + by).clamp(0.0, 20.0), at));
        }
    }

    /// Someone pressed one of the buttons to zoom.
    pub(crate) fn zoom_step(&mut self, map: &str, by: i32) {
        if let Some(view) = self.map_named(map) {
            self.zoom_map(map, view, by as f64 * CLOSER, (view.w as f64 / 2.0, view.h as f64 / 2.0), false);
        }
    }

    /// Two fingers move apart, or a touchpad says so: the map here gets this much closer, in
    /// hundredths. True if there is one.
    pub fn zoom(&mut self, x: i32, y: i32, by: i32) -> bool {
        self.under_hand(x, y, |s| s.zoom_here(x, y, by))
    }

    fn zoom_here(&mut self, x: i32, y: i32, by: i32) -> bool {
        self.slides();
        self.on.travel.pulls = None;
        let Some((map, view, at)) = self.map_under(x, y) else { return false };
        self.zoom_map(&map, view, by.clamp(-400, 400) as f64 / 100.0, at, true);
        true
    }

    /// The button went down here. On a map, it may be going to pull it along.
    pub(crate) fn takes_map(&mut self, x: i32, y: i32) -> bool {
        let Some(i) = self.map_at(x, y) else { return false };
        let Target::Map { name, .. } = &self.on.scene.hits[i].target else { return false };
        self.held = None;
        self.on.travel.pulls = Some(Pulls { map: name.clone(), from: (x, y), last: (x, y), far: false });
        true
    }

    /// It moved while it's held down. True if that pulls a map.
    pub(crate) fn drags_map(&mut self, x: i32, y: i32) -> bool {
        let Some(mut p) = self.on.travel.pulls.take() else { return false };
        let (dx, dy) = (x.saturating_sub(p.last.0), y.saturating_sub(p.last.1));
        let far = (x - p.from.0).abs().max((y - p.from.1).abs());
        p.far |= far > SHAKES;
        if p.far {
            if let Some(view) = self.map_named(&p.map) {
                self.pull_map(&p.map, view, dx as f64, dy as f64);
            }
            p.last = (x, y);
        }
        self.on.travel.pulls = Some(p);
        true
    }

    /// It came up again. True if it pulled a map, so that it pressed nothing.
    pub(crate) fn drops_map(&mut self) -> Option<bool> {
        self.on.travel.pulls.take().map(|p| p.far)
    }

    fn map_named(&self, map: &str) -> Option<View> {
        self.on.scene.hits.iter().find_map(|h| match &h.target {
            Target::Map { name, view, .. } if name == map => Some(*view),
            _ => None,
        })
    }

    /// A finger moves here, or what it set in motion goes on. True if that is for a map.
    pub(crate) fn pans_map(&mut self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        let down = self.finger_at();
        let map = match (&self.on.travel.glides, down) {
            (Some((map, _)), Some(_)) => map.clone(),
            (Some((map, ago)), None) if *ago < GOES_ON_MS => map.clone(),
            (_, Some((x, y))) => match self.map_under(x, y) {
                Some((map, ..)) => map,
                None => return false,
            },
            // A wheel. It scrolls the page, unless there is nothing to scroll.
            (_, None) => {
                let Some((map, view, at)) = self.map_under(x, y).filter(|_| self.fits()) else { return false };
                self.zoom_map(&map, view, -(dy as f64) * WHEEL, at, true);
                return true;
            }
        };
        self.on.travel.glides = Some((map.clone(), 0));
        if let Some(view) = self.map_named(&map) {
            self.pull_map(&map, view, -(dx as f64), -(dy as f64));
        }
        true
    }

    /// A finger came down, so what moved before is over.
    pub(crate) fn stops_map(&mut self, down: bool) {
        if down {
            self.on.travel.glides = None;
        }
    }

    /// A key for the map that has the focus. True if it was one.
    pub(crate) fn steers_map(&mut self, key: Key) -> bool {
        let Some(Target::Map { name, view, .. }) = self.keys.page().and_then(|i| self.on.scene.hits.get(i)).map(|h| &h.target) else { return false };
        let (map, view) = (name.clone(), *view);
        let (dx, dy) = match key {
            Key::Left => (STEP, 0.0),
            Key::Right => (-STEP, 0.0),
            Key::Up => (0.0, STEP),
            Key::Down => (0.0, -STEP),
            Key::Char('+' | '=') => {
                self.zoom_step(&map, 1);
                return true;
            }
            Key::Char('-') => {
                self.zoom_step(&map, -1);
                return true;
            }
            _ => return false,
        };
        self.pull_map(&map, view, dx, dy);
        true
    }

    /// The same place was clicked twice: come closer, unless a press there means something.
    pub(crate) fn closer(&mut self, i: usize, at: (i32, i32)) {
        if let Some(Target::Map { name, view, action, corner }) = self.on.scene.hits.get(i).map(|h| &h.target) {
            if action.is_null() {
                let (map, view, at) = (name.clone(), *view, ((at.0 + corner.0) as f64, (at.1 + corner.1) as f64));
                self.zoom_map(&map, view, CLOSER, at, false);
            }
        }
    }

    /// The page goes away. Where a hand left its maps counts, also if that was just now.
    pub(crate) fn leaves_maps(&mut self) {
        let mut travel = core::mem::take(&mut self.on.travel);
        if let Page::View(name) = &self.on.page {
            for (map, h) in travel.held.into_iter().filter(|(_, h)| h.sent.is_none()) {
                let view = h.to.map_or(h.view, |(zoom, (x, y))| h.view.zoomed(zoom - h.view.zoom, x, y));
                travel.late.push(moves(name, &map, view.spot()));
            }
        }
        self.on.travel.late = travel.late;
    }

    /// Tell the system where a map came to rest, and let go of those that it has there.
    pub(crate) fn rested(&mut self, state: &State) -> Option<Command> {
        if let Some(late) = self.on.travel.late.pop() {
            return Some(late);
        }
        let Page::View(name) = &self.on.page else { return None };
        if self.on.travel.held.is_empty() {
            return None;
        }
        let view = state.views.get(name)?;
        let busy = self.on.travel.pulls.is_some() || self.finger_at().is_some();
        let mut send = None;
        let mut over = Vec::new();
        self.on.tree.walk(&mut |n| {
            let Node::Map(m) = n else { return };
            let Some(h) = self.on.travel.held.get(m.id()).filter(|h| h.to.is_none()) else { return };
            let now = view.moved(m);
            match h.sent {
                Some((_, before)) if now != before || h.still_ms > LONG_MS => over.push(m.id().to_string()),
                Some(_) => {}
                None if h.still_ms < REST_MS || busy || send.is_some() => {}
                None if now.unwrap_or_else(|| m.says()) == h.view.spot() => over.push(m.id().to_string()),
                None => send = Some((m.id().to_string(), h.view.spot(), now)),
            }
        });
        for map in over {
            self.on.travel.held.remove(&map);
            self.on.travel.moved = true;
        }
        let (map, spot, before) = send?;
        if let Some(h) = self.on.travel.held.get_mut(&map) {
            (h.sent, h.still_ms) = (Some((spot, before)), 0);
        }
        Some(moves(name, &map, spot))
    }
}

fn moves(view: &str, map: &str, to: Spot) -> Command {
    Command::MapMove { name: view.into(), map: map.into(), center: (to.lat, to.lon), zoom: Some(to.zoom) }
}
