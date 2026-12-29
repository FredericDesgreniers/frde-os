//! The picture component: a photo, a screenshot or a drawing from elsewhere. Its place on the page is
//! there from the start, and what is in the file comes later, once it's in sight or close to that.
use crate::{
    canvas::Canvas,
    layout::{Called, Ctx},
    prim::{Place, Rest},
    Fonts, Op, Rect, Style, Target, What,
};
use alloc::{string::String, vec::Vec};
use fos_json::{FromJson, ToJson, Value};
use fos_picture::fit;

/// The largest that one gets, also if there is more room.
const LARGEST: i32 = 4000;
/// How wide one is until it's known how wide it really is, if nothing says so.
const WIDTH: i32 = 320;
const RADIUS: i32 = 12;
const LONGEST: usize = 2000;

/// `src` is where the file is. It's shown as large as it is, or as fits in `width` and `height`.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct Picture {
    pub src: String,
    /// What is in it, for who can't see it, and when it doesn't come.
    #[json(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[json(skip_serializing_if = "Value::is_null")]
    pub action: Value,
    #[json(flatten)]
    pub place: Place,
    #[json(flatten, skip_serializing)]
    pub rest: Rest,
}

impl Picture {
    pub(crate) const HAS: &'static str = "src, label, action, width, height, min, max, x, y";

    pub fn called(&self) -> &str {
        if self.label.is_empty() { "Picture" } else { &self.label }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let known = ["https://", "t3://"].iter().any(|s| self.src.len() > s.len() && self.src.starts_with(s));
        let plain = self.src.len() <= LONGEST && self.src.bytes().all(|b| b.is_ascii_graphic());
        if known && plain { Ok(()) } else { Err("a picture needs a `src` where its file is: an address that starts with https://, without spaces".into()) }
    }

    /// Its size, as it is or as fits in here. Without a file there's only what it may take.
    pub(crate) fn sized(&self, fonts: &mut Fonts, width: Option<i32>, height: Option<i32>) -> (i32, i32) {
        let height = height.map(|h| h.clamp(1, LARGEST));
        match (fonts.pictures().size(&self.src), width) {
            (Some(size), _) => fit(size, (width.unwrap_or(LARGEST), height.unwrap_or(LARGEST))),
            (None, Some(w)) => (w, height.unwrap_or(w / 4 * 3).clamp(1, LARGEST)),
            (None, None) => height.map_or((WIDTH, WIDTH / 4 * 3), |h| (h / 3 * 4, h)),
        }
    }
}

impl Ctx<'_> {
    pub(crate) fn image(&mut self, p: &Picture, r: Rect, limit: Option<i32>) {
        let size = self.fonts.pictures().size(&p.src);
        // In the middle of a place that has another shape.
        let (w, h) = size.map_or((r.w, r.h), |s| fit(s, (r.w, r.h)));
        let r = Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h);
        let radius = RADIUS.min(w / 4).min(h / 4);
        if p.action.is_null() {
            self.say(r, p.called(), What::Picture);
        } else if self.hit(r, radius, Target::Button { action: p.action.clone(), main: false }, Called::Name(p.called())) {
            self.ring(r, radius);
        }
        let album = self.fonts.pictures();
        let (missing, fresh) = (album.is_missing(&p.src), album.version(&p.src));
        let words = if missing && h >= 60 { self.fitted(p.called(), Style::CAPTION, w - 24) } else { String::new() };
        // Nobody knows yet how wide it gets, so it may take all of the screen.
        let room = if size.is_some() { (w, h) } else { (i32::MAX, limit.unwrap_or(LARGEST)) };
        let (fill, ink) = (self.theme.control, self.theme.muted);
        self.scene.ops.push(Op::Picture { rect: r, from: p.src.clone(), room, fresh, missing, words, radius, fill, ink });
    }
}

/// Ask for the pictures that show in this part of the screen, or would after one more screen.
pub(crate) fn want(ops: &[Op], c: &Canvas, seen: Rect, by: (i32, i32), fonts: &mut Fonts) {
    for op in ops {
        let (Op::Picture { rect, .. } | Op::Group { rect, .. }) = op else { continue };
        let r = Rect { x: rect.x + by.0, y: rect.y + by.1, ..*rect };
        match op {
            _ if seen.intersect(&r).is_empty() => {}
            Op::Picture { from, room, .. } => {
                let n = c.scale();
                fonts.pictures().want(from, (room.0.min(c.size.w) * n, room.1.min(LARGEST) * n));
            }
            Op::Group { ops, .. } => want(ops, c, seen, (r.x, r.y), fonts),
            _ => {}
        }
    }
}

/// Draw one, or what stands in its place.
pub(crate) fn draw(c: &mut Canvas, fonts: &mut Fonts, r: Rect, op: &Op) {
    let Op::Picture { from, missing, words, radius, fill, ink, .. } = op else { return };
    if !c.shows(&r) {
        return;
    }
    let at = r.times(c.scale());
    if let Some(p) = fonts.pictures().look(from, (at.w, at.h)) {
        return c.rounded_off(r, *radius, |c| {
            for (y, row) in (at.y..).zip(p.px.chunks(p.w.max(1) as usize)) {
                if p.solid {
                    c.copy(at.x, y, row);
                } else {
                    (at.x..).zip(row).for_each(|(x, p)| c.blend(x, y, p & 0xff_ffff, (255 - (p >> 24)) * 256 / 255));
                }
            }
        });
    }
    c.panel(r, *radius, *fill, *fill);
    let size = 24.min(r.w).min(r.h);
    let line = if words.is_empty() { 0 } else { Style::CAPTION.line_height() + 6 };
    let top = r.y + (r.h - size - line) / 2;
    c.icon(fonts, if *missing { "circle-alert" } else { "image" }, Rect::new(r.x + (r.w - size) / 2, top, size, size), *ink);
    if line > 0 {
        let w = fonts.width(Style::CAPTION, words);
        c.text(fonts, Style::CAPTION, r.x + (r.w - w) / 2, top + size + 6, *ink, words);
    }
}

/// Where the pictures are that these draw, for tests.
pub(crate) fn all(ops: &[Op], by: (i32, i32), out: &mut Vec<(String, Rect)>) {
    for op in ops {
        match op {
            Op::Picture { from, rect, .. } => out.push((from.clone(), Rect { x: rect.x + by.0, y: rect.y + by.1, ..*rect })),
            Op::Group { rect, ops, .. } => all(ops, (rect.x + by.0, rect.y + by.1), out),
            _ => {}
        }
    }
}
