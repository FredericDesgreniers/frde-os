//! What is beside what on a screen: a small language, and how that divides the space.
//!
//! A layout is the name of a view, or a row or a column of layouts:
//!
//! ```json
//! {"row": ["Maps", {"column": ["Threads", null]}], "sizes": [2, 1]}
//! ```
//!
//! `null` is the empty pane, where the system shows its own pages. Every name is there
//! once, so that is all it takes to say which pane is meant.
//!
//! Owns: that language, what it refuses, where each pane goes, and every way to change a layout.
//! Never: knows what a view is, whether it exists, what has the focus, or how anything looks.
//! Instead: which layout a screen has goes in `harness`, drawing the panes and the hands on their edges in `shell`, components in `ui`.
//! Distrusts: every layout that it reads, and every size.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_json::{Error, FromJson, Map, Sink, Source, ToJson, Value};

/// More than any screen has room for. It keeps the work of a layout small, whoever wrote it.
pub const MAX_PANES: usize = 64;
pub const MAX_DEPTH: usize = 8;
/// The least room that a pane is of use in: as wide as a phone.
pub const MIN_W: i32 = 320;
pub const MIN_H: i32 = 220;
/// Between two panes. A hand has to find it.
pub const GAP: i32 = 12;
/// The shares of a row or a column are together this much.
const WHOLE: i32 = 1000;

/// A part of the screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// What is in a pane: a view, or nothing.
pub type Leaf = Option<String>;

/// It can only be a valid one: whoever makes or changes one can't get another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout(Part);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Pane(Leaf),
    /// At least two, each with its share of `WHOLE`.
    Split { down: bool, parts: Vec<(Part, i32)> },
}

/// Between two panes, where a hand can move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub area: Area,
    /// It lies between one above and one below, so it moves up and down.
    pub down: bool,
}

/// Where everything goes, in the order in which the layout has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub panes: Vec<(Leaf, Area)>,
    pub edges: Vec<Edge>,
}

/// These sizes as shares, so that they are `WHOLE` together and none is nothing.
fn shares(sizes: &[f64]) -> Vec<i32> {
    // Halved, because two very large ones could be infinite together.
    let all: f64 = sizes.iter().map(|s| s / sizes.len() as f64).sum();
    let mut out: Vec<i32> = sizes.iter().map(|s| ((s / sizes.len() as f64 / all * WHOLE as f64 + 0.5) as i32).clamp(1, WHOLE)).collect();
    let rest = WHOLE - out.iter().sum::<i32>();
    // The first of the largest, so that reading what was written changes nothing.
    let most = out.iter().copied().max().unwrap_or(0);
    if let Some(first) = out.iter_mut().find(|s| **s == most) {
        *first += rest;
    }
    out
}

fn equal(n: usize) -> Vec<i32> {
    shares(&vec![1.0; n])
}

impl Part {
    fn read(v: Value, deep: usize) -> Result<Part, String> {
        let mut o = match v {
            Value::Null => return Ok(Part::Pane(None)),
            Value::String(name) => return Ok(Part::Pane(Some(name))),
            Value::Object(o) => o,
            other => return Err(format!("{} isn't a layout: use the name of a view, null for an empty pane, {{\"row\": [...]}} or {{\"column\": [...]}}", brief(&other))),
        };
        if deep >= MAX_DEPTH {
            return Err(format!("a layout can be {MAX_DEPTH} rows and columns deep"));
        }
        let (row, column, sizes) = (o.remove("row"), o.remove("column"), o.remove("sizes"));
        if let Some(key) = o.keys().next() {
            return Err(format!("a layout has no {}: only row or column, and sizes", brief(&key.to_string().into())));
        }
        let (down, all) = match (row, column) {
            (Some(Value::Array(all)), None) => (false, all),
            (None, Some(Value::Array(all))) => (true, all),
            _ => return Err("a layout has either a row or a column, with a list of what is in it".into()),
        };
        // Before the work, and not after it.
        if all.len() > MAX_PANES {
            return Err(too_many());
        }
        let parts = all.into_iter().map(|v| Part::read(v, deep + 1)).collect::<Result<Vec<_>, _>>()?;
        if parts.is_empty() {
            return Err("a row or a column has to have something in it".into());
        }
        let sizes = match sizes {
            None => equal(parts.len()),
            Some(Value::Array(s)) if s.len() == parts.len() => {
                let sizes: Option<Vec<f64>> = s.iter().map(|v| v.as_f64().filter(|n| n.is_finite() && *n > 0.0)).collect();
                shares(&sizes.ok_or("sizes are numbers above 0, such as [2, 1] for one that is twice as large")?)
            }
            Some(_) => return Err(format!("sizes has to be a list with {}: one for each part", parts.len())),
        };
        Ok(Part::Split { down, parts: parts.into_iter().zip(sizes).collect() }.simple())
    }

    fn write(&self) -> Value {
        match self {
            Part::Pane(name) => name.as_deref().map_or(Value::Null, Value::from),
            Part::Split { down, parts } => {
                let mut o = Map::new();
                let all: Vec<Value> = parts.iter().map(|(p, _)| p.write()).collect();
                o.insert(if *down { "column" } else { "row" }.into(), Value::Array(all));
                let sizes: Vec<i32> = parts.iter().map(|(_, s)| *s).collect();
                if sizes != equal(sizes.len()) {
                    o.insert("sizes".into(), Value::Array(sizes.into_iter().map(Value::from).collect()));
                }
                Value::Object(o)
            }
        }
    }

    /// One thing is no row.
    fn simple(self) -> Part {
        match self {
            Part::Split { mut parts, .. } if parts.len() == 1 => parts.remove(0).0,
            part => part,
        }
    }

    fn leaves<'a>(&'a self, out: &mut Vec<Option<&'a str>>) {
        match self {
            Part::Pane(name) => out.push(name.as_deref()),
            Part::Split { parts, .. } => parts.iter().for_each(|(p, _)| p.leaves(out)),
        }
    }

    fn depth(&self) -> usize {
        match self {
            Part::Pane(_) => 0,
            Part::Split { parts, .. } => 1 + parts.iter().map(|(p, _)| p.depth()).max().unwrap_or(0),
        }
    }

    /// The pane with this in it.
    fn find(&mut self, leaf: Option<&str>) -> Option<&mut Part> {
        match self {
            Part::Pane(name) if name.as_deref() == leaf => Some(self),
            Part::Pane(_) => None,
            Part::Split { parts, .. } => parts.iter_mut().find_map(|(p, _)| p.find(leaf)),
        }
    }

    fn without(self, leaf: Option<&str>) -> Option<Part> {
        match self {
            Part::Pane(name) => (name.as_deref() != leaf).then_some(Part::Pane(name)),
            Part::Split { down, parts } => {
                let left: Vec<(Part, i32)> = parts.into_iter().filter_map(|(p, s)| Some((p.without(leaf)?, s))).collect();
                if left.is_empty() {
                    return None;
                }
                // The others get its room, each as much more as it's larger.
                let sizes = shares(&left.iter().map(|(_, s)| *s as f64).collect::<Vec<_>>());
                Some(Part::Split { down, parts: left.into_iter().zip(sizes).map(|((p, _), s)| (p, s)).collect() }.simple())
            }
        }
    }

    /// The least width and height that all of it needs.
    fn least(&self) -> (i32, i32) {
        let Part::Split { down, parts } = self else { return (MIN_W, MIN_H) };
        let gaps = GAP * (parts.len() as i32 - 1);
        let all = parts.iter().map(|(p, _)| p.least());
        let (w, h) = all.fold((0, 0), |(w, h), (pw, ph)| if *down { (w.max(pw), h + ph) } else { (w + pw, h.max(ph)) });
        if *down { (w, h + gaps) } else { (w + gaps, h) }
    }

    /// How long each part gets, of at least as much as `least`.
    fn lengths(down: bool, parts: &[(Part, i32)], room: i32) -> Vec<i32> {
        let least: Vec<i32> = parts.iter().map(|(p, _)| if down { p.least().1 } else { p.least().0 }).collect();
        let mut fixed = vec![false; parts.len()];
        let room = room - GAP * (parts.len() as i32 - 1);
        loop {
            let left = room - least.iter().zip(&fixed).filter(|(_, f)| **f).map(|(n, _)| n).sum::<i32>();
            let of: i32 = parts.iter().zip(&fixed).filter(|(_, f)| !**f).map(|((_, s), _)| s).sum();
            let mut out: Vec<i32> = parts.iter().enumerate().map(|(i, (_, s))| if fixed[i] { least[i] } else { (left as i64 * *s as i64 / of.max(1) as i64) as i32 }).collect();
            // One that would be too small gets what it needs, and the others share what that leaves.
            let small: Vec<usize> = (0..parts.len()).filter(|i| !fixed[*i] && out[*i] < least[*i]).collect();
            if small.is_empty() {
                // What is lost by rounding.
                let rest = room - out.iter().sum::<i32>();
                if let Some(i) = (0..parts.len()).rfind(|i| !fixed[*i]).or(parts.len().checked_sub(1)) {
                    out[i] += rest;
                }
                return out;
            }
            small.into_iter().for_each(|i| fixed[i] = true);
        }
    }

    fn place(&self, at: Area, out: &mut Placed) {
        let (down, parts) = match self {
            Part::Pane(name) => return out.panes.push((name.clone(), at)),
            Part::Split { down, parts } => (*down, parts),
        };
        let mut from = if down { at.y } else { at.x };
        for (i, ((part, _), long)) in parts.iter().zip(Part::lengths(down, parts, if down { at.h } else { at.w })).enumerate() {
            let along = |from: i32, long: i32| if down { Area { y: from, h: long, ..at } } else { Area { x: from, w: long, ..at } };
            if i > 0 {
                out.edges.push(Edge { area: along(from - GAP, GAP), down });
            }
            part.place(along(from, long), out);
            from += long + GAP;
        }
    }

    /// Move the edge that `place` gave this number. `n` counts down along the way.
    fn drag(&mut self, n: &mut usize, by: i32, at: Area) -> bool {
        let Part::Split { down, parts } = self else { return false };
        let down = *down;
        let mut long = Part::lengths(down, parts, if down { at.h } else { at.w });
        let mut from = if down { at.y } else { at.x };
        for i in 0..parts.len() {
            if i > 0 {
                if *n == 0 {
                    let least = |p: &Part| if down { p.least().1 } else { p.least().0 };
                    let both = long[i - 1] + long[i];
                    let most = (both - least(&parts[i].0)).max(least(&parts[i - 1].0));
                    long[i - 1] = long[i - 1].saturating_add(by).clamp(least(&parts[i - 1].0), most);
                    long[i] = both - long[i - 1];
                    let sizes = shares(&long.iter().map(|n| *n as f64).collect::<Vec<_>>());
                    parts.iter_mut().zip(sizes).for_each(|((_, s), new)| *s = new);
                    return true;
                }
                *n -= 1;
            }
            let area = if down { Area { y: from, h: long[i], ..at } } else { Area { x: from, w: long[i], ..at } };
            if parts[i].0.drag(n, by, area) {
                return true;
            }
            from += long[i] + GAP;
        }
        false
    }
}

fn too_many() -> String {
    format!("a layout can have {MAX_PANES} panes")
}

/// The start of something that is in an error, which shouldn't be long.
fn brief(v: &Value) -> String {
    let text = v.to_string();
    if text.chars().count() <= 60 { text } else { text.chars().take(60).chain("…".chars()).collect() }
}

impl Layout {
    /// All of the screen for one.
    pub fn one(leaf: Leaf) -> Layout {
        Layout(Part::Pane(leaf))
    }

    /// The one place where a layout comes to be from something that may not be one.
    fn checked(part: Part) -> Result<Layout, String> {
        let mut all = Vec::new();
        part.leaves(&mut all);
        if all.len() > MAX_PANES {
            return Err(too_many());
        }
        if part.depth() > MAX_DEPTH {
            return Err(format!("a layout can be {MAX_DEPTH} rows and columns deep"));
        }
        all.sort_unstable();
        match all.windows(2).find(|w| w[0] == w[1]) {
            Some([Some(name), _]) => Err(format!("{} is in the layout twice, and a view can only be there once", brief(&(*name).into()))),
            Some(_) => Err("a layout can have only one empty pane".into()),
            None => Ok(Layout(part)),
        }
    }

    /// What is in it, in order.
    pub fn leaves(&self) -> Vec<Option<&str>> {
        let mut out = Vec::new();
        self.0.leaves(&mut out);
        out
    }

    /// The names in it.
    pub fn views(&self) -> impl Iterator<Item = &str> {
        self.leaves().into_iter().flatten()
    }

    pub fn has(&self, leaf: Option<&str>) -> bool {
        self.leaves().contains(&leaf)
    }

    pub fn is_split(&self) -> bool {
        matches!(self.0, Part::Split { .. })
    }

    /// Put this where something else is. If it's already elsewhere, that pane is the one, and what
    /// is here stays, unless this is the empty one: two of those would be one too many, so this one closes.
    #[must_use]
    pub fn put(&self, here: Option<&str>, new: Leaf) -> Layout {
        if here == new.as_deref() {
            return self.clone();
        }
        if self.has(new.as_deref()) {
            return if new.is_none() { self.without(here).unwrap_or(Layout::one(None)) } else { self.clone() };
        }
        let mut out = self.clone();
        if let Some(pane) = out.0.find(here) {
            *pane = Part::Pane(new);
        }
        out
    }

    /// Without this one. `None` if there is nothing else.
    pub fn without(&self, leaf: Option<&str>) -> Option<Layout> {
        self.0.clone().without(leaf).map(Layout)
    }

    /// Give half of the room that something has to another, right of it or below it.
    pub fn beside(&self, here: Option<&str>, new: Leaf, down: bool) -> Result<Layout, String> {
        let mut out = self.0.clone();
        if let Some(pane) = out.find(here) {
            let old = core::mem::replace(pane, Part::Pane(None));
            *pane = Part::Split { down, parts: [old, Part::Pane(new)].into_iter().zip(equal(2)).collect() };
        }
        Layout::checked(out)
    }

    /// Where everything goes. `None` if there isn't enough room for all of it.
    pub fn place(&self, at: Area) -> Option<Placed> {
        let (w, h) = self.0.least();
        // One alone is as large as the screen, however small that is.
        if self.is_split() && (at.w < w || at.h < h) {
            return None;
        }
        let mut out = Placed::default();
        self.0.place(at, &mut out);
        Some(out)
    }

    /// Move an edge by this many pixels, by its number in `place`. No pane gets too small.
    #[must_use]
    pub fn drag(&self, mut edge: usize, by: i32, at: Area) -> Layout {
        let mut out = self.clone();
        if self.place(at).is_some() {
            out.0.drag(&mut edge, by, at);
        }
        out
    }
}

impl FromJson for Layout {
    fn read<S: Source>(from: S) -> fos_json::Result<Self> {
        Part::read(from.value()?, 0).and_then(Layout::checked).map_err(Error::new)
    }
}

impl ToJson for Layout {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        self.0.write().write(to)
    }
}
