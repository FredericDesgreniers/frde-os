//! The map component: what someone can say about one, and how it's put together from
//! its ground, what is drawn on it, and what can be pressed.
use crate::{
    draw::{arc, stroke, UNIT},
    layout::{Called, Ctx},
    maps::Moved,
    prim::{unknown, Place, Rest},
    see_through, icon_names, Hit, Op, Rect, Style, Target, Theme, What,
};
use alloc::{format, string::{String, ToString}, vec, vec::Vec};
use fos_map::{clip_area, clip_line, thin, Spot, View, MOST_ZOOM};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_MARKERS: usize = 300;
/// How high one is that doesn't say so.
pub(crate) const HEIGHT: i32 = 360;
/// The largest that one gets, also if there is more room.
const LARGEST: i32 = 4000;
/// How close a map is that only says where, and the closest that it goes by itself to show everything.
const CLOSE: f64 = 13.0;
const CLOSEST: f64 = 15.0;
const RADIUS: i32 = 12;
/// How many rows all edges on a map can cross together. A path can go up and down thousands of times,
/// and drawing takes as long as that is. A detailed route across a large map takes about 50 000.
const MOST_WORK: f64 = 500_000.0;
/// Each shape is also drawn over all that is between its ends, and so many pixels of that take as long
/// as a row. Of the largest maps, no screen shows more than some of it at once.
const PIXELS: f64 = 400.0;
const IN_SIGHT: f64 = 4e6;
/// The buttons to zoom.
const BUTTON: i32 = 36;
/// Whose map it is has to be on it.
const CREDIT: [&str; 2] = ["OpenFreeMap © OpenMapTiles", "Data from OpenStreetMap"];

/// A map of the world: `center` is in its middle, as latitude and longitude, or all
/// that is on it is in sight. People can pull it along and zoom, and `map.move` does the same.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Map {
    /// Of a view with more than one, each needs its own.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<Drawn>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// What pressing the map itself does, for an app with the place pressed.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub action: Value,
    /// Only a picture of itself.
    #[serde(skip)]
    pub fixed: bool,
    #[serde(flatten)]
    pub place: Place,
    #[serde(flatten, skip_serializing)]
    pub rest: Rest,
}

/// A place on it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Marker {
    pub at: [f64; 2],
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub action: Value,
}

/// Something drawn on it: a `path` of places, or a `circle` with a latitude, a
/// longitude and how many metres it reaches. A path with a `width` is a line, and
/// without one it's an area.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Drawn {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub circle: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
}

impl Map {
    /// The name that it moves under.
    pub fn id(&self) -> &str {
        if self.name.is_empty() { "map" } else { &self.name }
    }

    /// What it's called for people.
    pub fn called(&self) -> &str {
        if self.name.is_empty() { "Map" } else { &self.name }
    }

    /// Where it looks before anyone moves it, when it's this large.
    pub fn home(&self, w: i32, h: i32) -> Spot {
        let zoom = self.zoom;
        if let Some([lat, lon]) = self.center {
            return Spot { lat, lon, zoom: zoom.unwrap_or(CLOSE) }.tidy();
        }
        let mut all: Vec<(f64, f64)> = self.markers.iter().map(|m| (m.at[0], m.at[1])).collect();
        for s in &self.shapes {
            all.extend(s.path.iter().map(|p| (p[0], p[1])));
            if let Some([lat, lon, metres]) = s.circle {
                // A degree of latitude is 111 km everywhere, and one of longitude shorter to the north.
                let up = metres.abs().min(1e7) / 111_195.0;
                let aside = up * View::new(Spot { lat, lon, zoom: 5.0 }, 1, 1).long(1.0, lat) / View::new(Spot { lat: 0.0, lon, zoom: 5.0 }, 1, 1).long(1.0, 0.0);
                all.extend([(lat - up, lon), (lat + up, lon), (lat, lon - aside.min(180.0)), (lat, lon + aside.min(180.0))]);
            }
        }
        let fit = View::around(&all, w, h, zoom.unwrap_or(CLOSEST).min(MOST_ZOOM));
        // With nothing to show, it's the world once, or as much of it as there is room for.
        let world = (0..=2).rev().find(|z| 256 << z <= w).unwrap_or(0) as f64;
        fit.unwrap_or(Spot { lat: 20.0, lon: 0.0, zoom: zoom.unwrap_or(world) }).tidy()
    }

    /// The same for any size. Where someone moved the map to holds for as long as this stays the same.
    pub fn says(&self) -> Spot {
        self.home(640, 400)
    }

    pub(crate) fn count(&self) -> usize {
        self.shapes.iter().map(|s| s.path.len() + if s.circle.is_some() { 181 } else { 0 }).sum()
    }

    pub(crate) fn check(&self, color: &dyn Fn(&str, &String) -> Result<(), String>, action_ok: &mut dyn FnMut(&Value) -> Result<(), String>) -> Result<(), String> {
        unknown("a map", &self.rest, "name, center, zoom, markers, shapes, action")?;
        if self.name.len() > 40 {
            return Err("the name of a map can have at most 40 characters".into());
        }
        let place = |what: &str, lat: f64, lon: f64| match (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
            true => Ok(()),
            false => Err(format!("{what}: [{lat}, {lon}] isn't a place. The latitude comes first, from -90 to 90, and then the longitude, from -180 to 180")),
        };
        if let Some([lat, lon]) = self.center {
            place("the `center` of a map", lat, lon)?;
        }
        if self.zoom.is_some_and(|z| !(0.0..=MOST_ZOOM).contains(&z)) {
            return Err(format!("the `zoom` of a map goes from 0 for the world over 13 for a town to {MOST_ZOOM} for a house"));
        }
        if self.markers.len() > MAX_MARKERS {
            return Err(format!("a map can have at most {MAX_MARKERS} markers"));
        }
        for m in &self.markers {
            place("a marker", m.at[0], m.at[1])?;
            color("a marker", &m.color)?;
            if !m.icon.is_empty() && !icon_names().any(|n| n == m.icon) {
                return Err(format!("there is no icon \"{}\", only: {}", m.icon, icon_names().collect::<Vec<_>>().join(" ")));
            }
            if !m.action.is_null() {
                if m.label.is_empty() {
                    return Err("a marker with an `action` needs a `label` that says what it is".into());
                }
                action_ok(&m.action).map_err(|e| format!("marker \"{}\": {e}", m.label))?;
            }
        }
        for s in &self.shapes {
            color("a shape on a map", &s.color)?;
            match (s.path.len(), s.circle) {
                (0, Some([lat, lon, metres])) => {
                    place("a circle on a map", lat, lon)?;
                    if !(0.0..=2e7).contains(&metres) {
                        return Err("the third number of a `circle` on a map is how many metres it reaches".into());
                    }
                }
                (2.., None) => s.path.iter().try_for_each(|p| place("a path on a map", p[0], p[1]))?,
                _ => return Err("a shape on a map has either a `path` of at least two places, or a `circle`".into()),
            }
            if s.width.is_some_and(|w| !(0.0..=100.0).contains(&w)) {
                return Err("the `width` of a path on a map is in pixels, up to 100".into());
            }
        }
        if !self.action.is_null() {
            action_ok(&self.action).map_err(|e| format!("map: {e}"))?;
        }
        Ok(())
    }

    /// Everything on it that can be pressed, and what that is called.
    pub fn presses(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.markers.iter().filter(|m| !m.action.is_null()).map(|m| (&m.label, &m.action))
    }
}

impl Ctx<'_> {
    pub(crate) fn map(&mut self, m: &Map, r: Rect) {
        let r = Rect { w: r.w.min(LARGEST), h: r.h.min(LARGEST), ..r };
        let moved = self.data.map(m).unwrap_or_else(|| Moved { spot: m.home(r.w, r.h), still: true });
        let view = View::new(moved.spot, r.w, r.h);
        let t = *self.theme;
        let (outside, first) = (self.on, self.scene.hits.len());
        let focused = !m.fixed && self.hit(r, RADIUS, Target::Map { name: m.id().into(), view, action: m.action.clone(), corner: (0, 0) }, Called::Name(m.called()));
        if m.fixed {
            self.say(r, m.called(), What::Label);
        } else if self.scene.hits.len() > first {
            // Where something cuts it off, its corner is outside of what can be pressed.
            if let Some(Hit { rect, target: Target::Map { corner, .. }, .. }) = self.scene.hits.last_mut() {
                *corner = (rect.x - r.x, rect.y - r.y);
            }
            self.said_all(first);
        }
        let fresh = self.fonts.maps().show(view);
        let own = Rect::new(0, 0, r.w, r.h);
        let mut ops = vec![Op::Map { rect: own, name: m.id().into(), view, still: moved.still, fresh, light: t.light, names: false }];
        let mut work = MOST_WORK;
        for s in &m.shapes {
            draw_shape(s, &view, &t, &mut work, &mut ops);
        }
        ops.push(Op::Map { rect: own, name: m.id().into(), view, still: moved.still, fresh, light: t.light, names: true });
        self.credit(r, &t, &mut ops);
        // A few pixels past the edge there is still a part of it.
        let sight = own.inset(-20);
        let seen: Vec<(&Marker, (i32, i32))> = m.markers.iter().filter_map(|m| {
            let (x, y) = view.find(m.at[0], m.at[1]);
            let at = (x.clamp(-1e6, 1e6) as i32, y.clamp(-1e6, 1e6) as i32);
            sight.contains(at.0, at.1).then_some((m, at))
        }).collect();
        let mut taken: Vec<Rect> = seen.iter().map(|(m, at)| self.marker(m, *at, &t, &mut ops)).collect();
        for (m, dot) in seen {
            // Beyond the edge, it's someone else's place.
            let on = Rect::new(r.x + dot.0 - 14, r.y + dot.1 - 14, 28, 28).intersect(&r);
            if m.action.is_null() || on.is_empty() {
                self.say(on, &m.label, What::Text);
            } else {
                let before = self.scene.hits.len();
                if self.hit(on, 14, Target::Button { action: m.action.clone(), main: false }, Called::Name(&m.label)) {
                    ops.push(Op::Ring { rect: Rect::new(dot.0 - 14, dot.1 - 14, 28, 28), radius: 14, out: 2, color: t.accent });
                }
                self.said_all(before);
            }
            self.marker_label(m, dot, own, &mut taken, &t, &mut ops);
        }
        if !m.fixed && r.w >= 160 && r.h >= 150 {
            for (i, (by, name, called)) in [(1, "plus", "Closer"), (-1, "minus", "Farther away")].into_iter().enumerate() {
                let own = Rect::new(r.w - BUTTON - 10, 10 + i as i32 * (BUTTON + 6), BUTTON, BUTTON);
                let on = Rect { x: own.x + r.x, y: own.y + r.y, ..own };
                let before = self.scene.hits.len();
                let focused = self.hit(on, 10, Target::Zoom { map: m.id().into(), by }, Called::Name(called));
                self.said_all(before);
                ops.push(Op::Panel { rect: own, radius: 10, border: t.border, fill: t.surface });
                ops.push(Op::Icon { rect: own.inset(9), name, color: t.text });
                if focused {
                    ops.push(Op::Ring { rect: own, radius: 10, out: 1, color: t.accent });
                }
            }
        }
        if self.fonts.maps().is_cut_off() && r.w >= 200 {
            let text = "More of the map can't be loaded now.";
            let (w, h) = (self.fonts.width(Style::CAPTION, text), Style::CAPTION.line_height());
            if w + 28 <= r.w {
                ops.push(Op::Panel { rect: Rect::new(8, 8, w + 16, h + 8), radius: 8, border: t.border, fill: t.surface });
                ops.push(Op::Text { rect: Rect::new(16, 12, w, h), style: Style::CAPTION, color: t.muted, text: text.into() });
                self.say(Rect::new(r.x + 16, r.y + 12, w, h), text, What::Text);
            }
        }
        // What is on it has said all that belongs to it.
        self.on = outside;
        self.scene.ops.push(Op::Group { rect: r, radius: RADIUS, ops });
        if focused {
            self.ring(r, RADIUS);
        }
    }

    /// What was said since the last thing to press belongs to that, if there was room for it.
    fn said_all(&mut self, before: usize) {
        let end = self.scene.says.len();
        if let Some(hit) = self.scene.hits.get_mut(before) {
            hit.says.end = end;
        }
    }

    fn credit(&mut self, r: Rect, t: &Theme, ops: &mut Vec<Op>) {
        let style = Style { size: 11, ..Style::CAPTION };
        let one = format!("{} {}", CREDIT[0], CREDIT[1]);
        let lines = if self.fonts.width(style, &one) + 12 <= r.w { vec![one.as_str()] } else { CREDIT.to_vec() };
        let high = style.line_height();
        let wide = lines.iter().map(|l| self.fonts.width(style, l)).max().unwrap_or(0);
        let back = Rect::new(r.w - wide - 10, r.h - high * lines.len() as i32 - 4, wide + 10, high * lines.len() as i32 + 4);
        ops.push(Op::Panel { rect: back, radius: 0, border: t.surface, fill: see_through(t.surface, 10) });
        for (i, l) in lines.iter().enumerate() {
            let rect = Rect::new(back.x + 5, back.y + 2 + i as i32 * high, self.fonts.width(style, l), high);
            ops.push(Op::Text { rect, style, color: t.muted, text: l.to_string() });
            self.say(Rect { x: rect.x + r.x, y: rect.y + r.y, ..rect }, l, What::Text);
        }
    }

    /// Returns where it is.
    fn marker(&mut self, m: &Marker, (x, y): (i32, i32), t: &Theme, ops: &mut Vec<Op>) -> Rect {
        let fill = t.fill(&m.color).unwrap_or(t.fills[0]) & 0xffffff;
        let icon = icon_names().find(|n| *n == m.icon);
        let half = if icon.is_some() { 13 } else { 8 };
        let rect = Rect::new(x - half, y - half, 2 * half, 2 * half);
        // Light on every map, and with a shadow of a line, so that it stands on it.
        ops.push(Op::Panel { rect: rect.inset(-3), radius: half + 3, border: see_through(0, 78), fill: see_through(0, 78) });
        ops.push(Op::Panel { rect: rect.inset(-2), radius: half + 2, border: 0xffffff, fill: 0xffffff });
        ops.push(Op::Panel { rect, radius: half, border: fill, fill });
        if let Some(name) = icon {
            ops.push(Op::Icon { rect: rect.inset(5), name, color: t.readable(t.text, fill) });
        }
        rect.inset(-2)
    }

    /// Beside it, where that is free. A name that finds no place is still said.
    fn marker_label(&mut self, m: &Marker, (x, y): (i32, i32), all: Rect, taken: &mut Vec<Rect>, t: &Theme, ops: &mut Vec<Op>) {
        if m.label.is_empty() {
            return;
        }
        let style = Style { size: 13, font: crate::Font::Semibold, even: false };
        let text = self.fitted(&m.label, style, 200.min(all.w - 40).max(20));
        let (w, h) = (self.fonts.width(style, &text) + 14, style.line_height() + 4);
        let half = if m.icon.is_empty() { 12 } else { 17 };
        let places = [Rect::new(x + half, y - h / 2, w, h), Rect::new(x - half - w, y - h / 2, w, h), Rect::new(x - w / 2, y + half, w, h), Rect::new(x - w / 2, y - half - h, w, h)];
        let free = |r: &&Rect| r.intersect(&all) == **r && taken.iter().all(|o| o.intersect(r).is_empty());
        let Some(rect) = places.iter().find(free).copied() else { return };
        taken.push(rect);
        ops.push(Op::Panel { rect, radius: 8, border: t.border, fill: t.surface });
        ops.push(Op::Text { rect: Rect::new(rect.x + 7, rect.y + 2, w - 14, h - 4), style, color: t.text, text });
    }
}

/// These lines without what nobody can see, and with fewer corners if they would take more work than
/// there is left. `each` is what a point takes by itself. Even straight lines can be too many: then
/// less than nothing is left, and `push` leaves the shape out.
fn simple(lines: Vec<Vec<(f64, f64)>>, least: f64, each: f64, left: &mut f64) -> Vec<Vec<(f64, f64)>> {
    if *left <= 0.0 {
        return vec![];
    }
    let work = |line: &Vec<(f64, f64)>| line.windows(2).map(|p| (p[1].1 - p[0].1).abs() + each).sum::<f64>() + each;
    let mut least = least;
    loop {
        let out: Vec<_> = lines.iter().map(|l| thin(l, least)).collect();
        let all: f64 = out.iter().map(work).sum();
        if all <= *left || least >= 2.0 * LARGEST as f64 {
            *left -= all;
            return out;
        }
        least = (least * 4.0).max(1.0);
    }
}

fn draw_shape(s: &Drawn, view: &View, t: &Theme, work: &mut f64, ops: &mut Vec<Op>) {
    let color = t.fill(&s.color).unwrap_or(t.fills[0]);
    let size = (view.w as f64, view.h as f64);
    let fine = |p: &(f64, f64)| ((p.0 * UNIT as f64) as i32, (p.1 * UNIT as f64) as i32);
    let mut push = |outlines: Vec<Vec<(i32, i32)>>, color: u32, work: &mut f64| {
        let of = |f: fn(&(i32, i32)) -> i32| {
            let all = || outlines.iter().flatten().map(f);
            all().min().zip(all().max()).map(|(a, b)| (a.div_euclid(UNIT), b.div_euclid(UNIT) + 1))
        };
        if let (Some((x1, x2)), Some((y1, y2))) = (of(|p| p.0), of(|p| p.1)) {
            let takes = ((x2 - x1) as f64 * (y2 - y1) as f64).min(IN_SIGHT) / PIXELS;
            if takes > *work {
                return;
            }
            *work -= takes;
            ops.push(Op::Shape { rect: Rect::new(x1, y1, x2 - x1, y2 - y1), outlines, color });
        }
    };
    let lines = |points: &[(f64, f64)], width: f64, work: &mut f64| {
        let mut out = vec![];
        for part in simple(clip_line(points, size, width + 4.0), 0.8, width + 1.0, work) {
            let part: Vec<_> = part.iter().map(fine).collect();
            stroke(&part, ((width * UNIT as f64) as i32).max(UNIT), &mut out);
        }
        out
    };
    let areas = |points: &[(f64, f64)], least: f64, work: &mut f64| -> Vec<Vec<(i32, i32)>> {
        simple(vec![clip_area(points, size, 10.0)], least, 1.0, work).iter().map(|l| l.iter().map(fine).collect()).collect()
    };
    // An area lets the map through, unless someone says how much.
    let area = |c: u32| if s.color.contains('/') { c } else { see_through(c & 0xffffff, 75) };
    if let Some([lat, lon, metres]) = s.circle {
        let (x, y) = view.find(lat, lon);
        let r = view.long(metres, lat);
        // Any size, from one that is always large enough to have fine steps.
        const ONE: i32 = 1 << 20;
        let round: Vec<(f64, f64)> = arc((0, 0), ONE, 0, 360).iter().map(|p| (x + p.0 as f64 / ONE as f64 * r, y + p.1 as f64 / ONE as f64 * r)).collect();
        let all = areas(&round, 0.0, work);
        push(all, area(color), work);
        let all = lines(&round, s.width.unwrap_or(2.0), work);
        push(all, color & 0xffffff, work);
        return;
    }
    let points = view.follow(s.path.iter().map(|p| (p[0], p[1])));
    match s.width.filter(|w| *w > 0.0) {
        Some(width) => {
            // An edge in between, so that it's clear of the streets that it follows.
            let all = lines(&points, width + 3.0, work);
            push(all, see_through(if t.light { 0xffffff } else { 0x10181d }, 30), work);
            let all = lines(&points, width, work);
            push(all, color, work);
        }
        None => {
            let all = areas(&points, 0.5, work);
            push(all, area(color), work);
            let mut edge = points.clone();
            edge.extend(points.first());
            let all = lines(&edge, 2.0, work);
            push(all, color & 0xffffff, work);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// How many rows the edges of these shapes cross, in units.
    fn rows(shapes: Value, w: i32, h: i32) -> (f64, usize) {
        let shapes: Vec<Drawn> = serde_json::from_value(shapes).unwrap();
        let view = View::new(Spot { lat: 0.0, lon: 0.0, zoom: 8.0 }, w, h);
        let (mut ops, mut work) = (vec![], MOST_WORK);
        shapes.iter().for_each(|s| draw_shape(s, &view, &Theme::DARK, &mut work, &mut ops));
        let lines: Vec<_> = ops.iter().filter_map(|o| if let Op::Shape { outlines, .. } = o { Some(outlines) } else { None }).flatten().collect();
        let pixels: f64 = ops.iter().filter_map(|o| if let Op::Shape { rect, .. } = o { Some(rect.w as f64 * rect.h as f64) } else { None }).sum();
        assert!(pixels <= MOST_WORK * PIXELS * (w as f64 * h as f64 / IN_SIGHT).max(1.0), "{pixels} pixels");
        let high = |l: &Vec<(i32, i32)>| (0..l.len()).map(|i| (l[i].1 - l[(i + 1) % l.len()].1).abs() as f64).sum::<f64>();
        (lines.iter().map(|l| high(l)).sum::<f64>() / UNIT as f64, lines.len())
    }

    /// Drawing takes as long as edges are high. An app can make a path go up and down thousands of times.
    #[test]
    fn shapes_only_take_so_much_work() {
        let zigzag: Vec<_> = (0..20_000).map(|i| [if i % 2 == 0 { 8.0 } else { -8.0 }, i as f64 * 0.0005 - 5.0]).collect();
        let apart: Vec<_> = (0..9000).map(|i| json!({"path": [[-8, i as f64 * 0.001 - 5.0], [8, i as f64 * 0.001 - 5.0]], "width": 3})).collect();
        // One that crosses the map from edge to edge, each time in a line of its own, so that no corner can go.
        let across: Vec<_> = (0..4000).map(|i| [if i % 2 == 0 { 12.0 } else { -12.0 }, i as f64 * 0.005 - 10.0]).collect();
        // Each leaves a point in two corners of a map of 1000 by 1000, and nothing between them.
        let corners: Vec<_> = (0..6000).map(|_| json!({"path": [[2.74, -2.8], [2.8, 2.74], [-2.74, 2.8]], "width": 1})).collect();
        let circles: Vec<_> = (1..110).map(|i| json!({"circle": [0, 0, 500_000 + 1000 * i]})).collect();
        for shapes in [json!([{"path": zigzag, "width": 6}]), json!([{"path": zigzag}]), json!([{"path": across, "width": 1}]), json!(apart), json!(corners), json!(circles)] {
            // An edge on each side of a line, and a little for its ends.
            for size in [1000, 4000] {
                let (rows, _) = rows(shapes.clone(), size, size);
                assert!(rows < 2.5 * MOST_WORK, "{rows}");
            }
        }
        // One that is only long keeps all its corners.
        let route: Vec<_> = (0..3000).map(|i| [i as f64 * 0.002 - 3.0, (i % 7) as f64 * 0.01]).collect();
        assert_eq!(rows(json!([{"path": route, "width": 6}]), 1000, 2000).1, 2 * (3000 + 2999));
    }
}
