//! Drawing maps. The ground of each is kept as a picture: while someone pulls it
//! along, only the strip that comes into sight is drawn, and no more is kept of it than
//! fits on the screen, however large a view makes its map. Names go on top of what is put
//! on the map, and each looks for a place where it covers no other.
use crate::{canvas::Canvas, draw::turn, ink::{Ink, FINE, MOST_WORK}, theme::MapLook, Font, Fonts, Rect, Style};
use alloc::{boxed::Box, collections::BTreeMap, string::String, vec, vec::Vec};
use fos_map::{Area, Atlas, Mark, Spot, Tile, TileId, View, Way, SIDE};

/// Names that were drawn, so that they needn't be again. A full map has about a hundred.
const SPRITES: usize = 700;
/// How many bytes they take together. All on a large screen take less.
const SPRITE_ROOM: usize = 16 << 20;
/// No map needs more names, and no more are looked at to find them.
const NAMES: usize = 160;
const TRIED: usize = 3000;
/// How much work all tiles of all maps on a page may take together each time it's drawn, as `Ink` counts it. A large screen full
/// of the densest city takes less than half.
const PICTURE_WORK: u32 = 64_000_000;
/// What looking at a part of a tile counts for.
const EACH_PART: u32 = 4;
/// Between two names.
const APART: i32 = 5;

/// Where someone moved a map to, and whether it stays there for now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub spot: Spot,
    pub still: bool,
}

/// What a map takes to draw: the tiles that came, and pictures made of them. All of
/// it is a cache.
#[derive(Default)]
pub struct Maps {
    atlas: Atlas,
    sheets: BTreeMap<String, Sheet>,
    sprites: BTreeMap<(Box<str>, Style, i32, i32), Sprite>,
    sprite_room: usize,
    /// Which maps of the page being drawn have a picture. The others are only land.
    pictured: Vec<String>,
    /// The maps of the page that was laid out last.
    shown: Vec<View>,
    /// Goes up when a map would look different.
    version: u64,
    seen: u64,
}

impl Maps {
    /// The next tile to ask for. What comes of it goes to `put`.
    pub fn wanted(&mut self) -> Option<TileId> {
        self.atlas.next(self.shown.iter().flat_map(|v| v.tiles()).map(|t| t.0))
    }

    /// What came for a tile, or `None` if nothing did.
    pub fn put(&mut self, id: TileId, data: Option<&[u8]>) {
        let before = self.is_cut_off();
        if self.atlas.put(id, data) || self.is_cut_off() != before {
            self.version += 1;
        }
    }

    /// Let this many milliseconds pass.
    pub fn pass(&mut self, ms: u64) {
        self.atlas.pass(ms);
    }

    /// Whether a map looks different since this was asked last.
    pub fn is_news(&mut self) -> bool {
        core::mem::replace(&mut self.seen, self.version) != self.version
    }

    /// Whether no tiles come for what is shown.
    pub(crate) fn is_cut_off(&self) -> bool {
        self.atlas.is_cut_off(self.shown.iter().flat_map(|v| v.tiles()).map(|t| t.0))
    }

    /// Where the maps are on the page that was laid out last.
    pub fn shown(&self) -> &[View] {
        &self.shown
    }

    /// A page is laid out, which says again what maps it has.
    pub(crate) fn begin(&mut self) {
        self.shown.clear();
    }

    /// Returns the version of what there is to draw.
    pub(crate) fn show(&mut self, view: View) -> u64 {
        self.shown.push(view);
        self.version
    }

    /// A page is drawn, on a screen of this size, with these maps in sight. There is room for two screens,
    /// which is enough for any page that scrolls up and down. Who comes first stays, or a page
    /// with too many would draw them all again each time.
    pub(crate) fn picture<'a>(&mut self, maps: impl Iterator<Item = (&'a str, Rect)>, screen: Rect) {
        let mut maps = maps.peekable();
        if maps.peek().is_none() {
            // Something small beside the page, such as a button. The maps on the page stay.
            return;
        }
        self.pictured.clear();
        let mut sizes = vec![];
        let mut room = 2 * screen.w as i64 * screen.h as i64;
        for (name, r) in maps {
            let part = in_sight(r, screen);
            let takes = part.w as i64 * part.h as i64;
            if takes <= room {
                room -= takes;
                self.pictured.push(name.into());
                sizes.push((part.w, part.h));
            }
        }
        // One that has another size now is drawn again anyway. Its old picture goes before any new one is made.
        self.sheets.retain(|n, s| self.pictured.iter().position(|p| p == n).is_none_or(|i| sizes[i] == (s.w, s.h)));
        // What was in sight before stays while there is room, for when it comes back.
        let before = self.sheets.iter().filter(|(n, _)| !self.pictured.contains(n)).map(|(_, s)| s.px.len() as i64);
        if before.sum::<i64>() > room || self.sheets.len() > 8 {
            self.sheets.retain(|n, _| self.pictured.contains(n));
        }
    }

    fn ground(&mut self, name: &str, view: &View, still: bool, c: &mut Canvas, r: Rect, look: &MapLook) {
        let scale = c.scale();
        let at = r.times(scale);
        let screen = c.size.times(scale);
        let part = in_sight(at, screen);
        if !self.pictured.iter().any(|n| n == name) {
            return c.fill(r, look.land);
        }
        let sheet = self.sheets.entry(name.into()).or_default();
        let old = sheet.world > 0.0 && (sheet.w, sheet.h) == (part.w, part.h) && sheet.land == look.land;
        // While it gets closer, the old picture grows with it. A sharp one follows.
        if !still && old {
            sheet.grown(view, c, r, look);
            return;
        }
        sheet.follow(view, part, scale, &mut self.atlas, look, PICTURE_WORK / self.pictured.len() as u32);
        for y in 0..sheet.h {
            c.copy(at.x + part.x, at.y + part.y + y, &sheet.px[(y * sheet.w) as usize..][..sheet.w as usize]);
        }
    }

    fn names(&mut self, name: &str, view: &View, fonts: &mut Fonts, c: &mut Canvas, r: Rect, look: &MapLook) {
        if !self.pictured.iter().any(|n| n == name) {
            return;
        }
        let key = Some((*view, self.version, c.scale()));
        let known = self.sheets.get_mut(name).filter(|s| s.named == key).map(|s| core::mem::take(&mut s.names));
        let names = known.unwrap_or_else(|| self.find_names(view, fonts));
        for n in &names {
            // Most of a very large map is out of sight.
            if !c.shows(&Rect { x: r.x + n.around.x, y: r.y + n.around.y, ..n.around }.inset(-8)) {
                continue;
            }
            let n_scale = c.scale();
            if self.sprites.len() > SPRITES || self.sprite_room > SPRITE_ROOM {
                self.sprites.clear();
                self.sprite_room = 0;
            }
            let sprite = self.sprites.entry((n.text.clone(), n.style, n_scale, n.slant)).or_insert_with(|| {
                let new = Sprite::new(&n.text, n.style, n.slant, n_scale, fonts);
                self.sprite_room += new.ink.len() + new.halo.len();
                new
            });
            let at = r.times(n_scale);
            let place = Rect::new(at.x + n.at.0 * n_scale - sprite.w / 2, at.y + n.at.1 * n_scale - sprite.h / 2, sprite.w, sprite.h);
            if n.dot {
                let r = Rect::new(r.x + n.on.0 - 3, r.y + n.on.1 - 3, 6, 6);
                c.panel(r, 3, look.halo, look.names[0]);
            }
            c.stamp(&sprite.halo, place, look.halo);
            c.stamp(&sprite.ink, place, look.names[n.color]);
        }
        if let Some(sheet) = self.sheets.get_mut(name) {
            (sheet.names, sheet.named) = (names, key);
        }
    }

    /// The names that there is room for, the most important first.
    fn find_names(&mut self, view: &View, fonts: &mut Fonts) -> Vec<Name> {
        let zoom = view.zoom;
        let mut sources: Vec<(TileId, i32)> = view.tiles().into_iter().filter_map(|(id, round)| Some((self.atlas.source(id)?, round))).collect();
        sources.sort();
        sources.dedup();
        let world = view.world();
        let all = Rect::new(0, 0, view.w, view.h);
        let mut wanted = Wanted::default();
        for (id, round) in sources {
            let Some((_, tile)) = self.atlas.best(id) else { continue };
            let n = (1u32 << id.z) as f64;
            let place = |p: [f64; 2]| {
                let x = (id.x as f64 + p[0] / SIDE as f64) / n + round as f64 - view.x;
                let y = (id.y as f64 + p[1] / SIDE as f64) / n - view.y;
                (x * world + view.w as f64 / 2.0, y * world + view.h as f64 / 2.0)
            };
            let on = |p: (f64, f64)| p.0 > -200.0 && p.1 > -40.0 && p.0 < view.w as f64 + 200.0 && p.1 < view.h as f64 + 40.0;
            for l in &tile.labels {
                let Some((first, style, color)) = shown(l.mark, l.rank, zoom) else { continue };
                let at = place(l.at.map(|v| v as f64));
                if on(at) && wanted.takes((first, l.rank)) {
                    let at = (at.0 as i32, at.1 as i32);
                    let dot = matches!(l.mark, Mark::City | Mark::Town) && zoom < 9.0 || matches!(l.mark, Mark::Place | Mark::Peak);
                    let below = if dot { style.line_height() / 2 + 3 } else { 0 };
                    wanted.add((first, l.rank), Name { text: tile.text(l.name).into(), style, color, on: at, at: (at.0, at.1 + below), slant: 0, dot, room: i32::MAX, around: Rect::default() });
                }
            }
            for s in tile.streets.iter().filter(|s| zoom >= named_from(s.kind)) {
                let (from, to) = (place(s.from.map(|v| v as f64)), place(s.to.map(|v| v as f64)));
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let long = fos_map::long(dx, dy);
                // About what the shortest names need, before measuring any.
                if long < 6.0 * tile.text(s.name).chars().count() as f64 {
                    continue;
                }
                let size = if s.kind >= Way::Secondary { 13 } else { 11 };
                let style = Style { font: Font::Regular, size, even: false };
                // A long one says its name again and again, always at the same places.
                let times = (long / 420.0) as i32 / 2;
                let slant = fos_map::slant(dx, dy) / 3 * 3;
                for i in -times.min(60)..=times.min(60) {
                    let part = 0.5 + i as f64 * 420.0 / long;
                    let at = (from.0 + dx * part, from.1 + dy * part);
                    let first = (40 + (Way::Motorway as u8 - s.kind as u8), i.unsigned_abs() as u8);
                    if on(at) && wanted.takes(first) {
                        let at = (at.0 as i32, at.1 as i32);
                        wanted.add(first, Name { text: tile.text(s.name).into(), style, color: 1, on: at, at, slant, dot: false, room: long as i32, around: Rect::default() });
                    }
                }
            }
        }
        let mut out: Vec<(Rect, Name)> = vec![];
        for (_, mut n) in wanted.best() {
            // A tile can have thousands of names, so only those that come this far are measured.
            let (w, h) = (fonts.width(n.style, &n.text), n.style.line_height() - 3);
            if w > n.room || !fonts.can_write(n.style.font, &n.text) {
                continue;
            }
            let (sin, cos) = turn(n.slant);
            let around = |a: i32, b: i32| ((a as i64 * cos.abs() + b as i64 * sin.abs()) / 4096) as i32;
            let (w, h) = (around(w, h), around(h, w));
            let mut r = Rect::new(n.at.0 - w / 2, n.at.1 - h / 2, w, h);
            if n.dot {
                r = r.around(&Rect::new(n.on.0 - 3, n.on.1 - 3, 6, 6));
            }
            if r.intersect(&all).is_empty() || out.iter().any(|(o, _)| !o.intersect(&r.inset(-APART)).is_empty()) {
                continue;
            }
            // The same name close by would only say it twice.
            let near = |o: &Name| o.text == n.text && (o.at.0 - n.at.0).abs().max((o.at.1 - n.at.1).abs()) < 260;
            if out.iter().any(|(_, o)| near(o)) {
                continue;
            }
            n.around = r;
            out.push((r, n));
            if out.len() >= NAMES {
                break;
            }
        }
        out.into_iter().map(|o| o.1).collect()
    }
}

/// The names that come first, of as many as there are. A tile can have thousands, and each street says
/// its name many times.
#[derive(Default)]
struct Wanted {
    names: Vec<((u8, u8), Name)>,
    /// From here on, there are enough that come before.
    enough: Option<(u8, u8)>,
}

impl Wanted {
    fn takes(&self, first: (u8, u8)) -> bool {
        self.enough.is_none_or(|e| first < e)
    }

    fn add(&mut self, first: (u8, u8), name: Name) {
        self.names.push((first, name));
        if self.names.len() >= 2 * TRIED {
            self.cut();
        }
    }

    fn cut(&mut self) {
        self.names.sort_by_key(|n| n.0);
        self.names.truncate(TRIED);
        self.enough = self.names.get(TRIED - 1).map(|n| n.0);
    }

    fn best(mut self) -> Vec<((u8, u8), Name)> {
        self.cut();
        self.names
    }
}

/// How early a name gets its place, and how it's written: in which style, and which of the look's colours.
fn shown(mark: Mark, rank: u8, zoom: f64) -> Option<(u8, Style, usize)> {
    let regular = |size| Style { font: Font::Regular, size, even: false };
    let bold = |size| Style { font: Font::Semibold, size, even: false };
    Some(match mark {
        Mark::Country if zoom < 8.0 => (0, bold(if rank <= 2 { 15 } else { 13 }), 0),
        Mark::City if zoom < 15.0 => (if zoom < 4.0 { 6 } else { 2 }, bold(if rank <= 4 && zoom > 6.0 { 15 } else { 13 }), 0),
        Mark::Region if (4.5..9.0).contains(&zoom) => (5, regular(13), 1),
        Mark::Ocean => (4, regular(13), 2),
        Mark::Town if zoom >= 7.0 => (8, bold(13), 0),
        Mark::Village if zoom >= 10.0 => (12, regular(13), 0),
        Mark::Airport if zoom >= 10.0 => (10, regular(11), 3),
        // Without a rank, and there are ponds and fountains among them.
        Mark::Pond if zoom >= 16.0 => (90, regular(11), 2),
        Mark::Lake if zoom >= 6.0 => (14, regular(11), 2),
        Mark::Suburb if (11.0..17.0).contains(&zoom) => (16, bold(11), 1),
        Mark::Peak if zoom >= 11.0 => (18, regular(11), 3),
        Mark::Hamlet if zoom >= 13.0 => (20, regular(11), 0),
        // Not everything that has a name at once: a street has hundreds.
        Mark::Place if zoom >= 15.0 && rank as f64 <= (zoom - 14.8) * 14.0 => (100, regular(11), 3),
        Mark::House if zoom >= 18.0 => (120, regular(11), 3),
        _ => return None,
    })
}

/// How close one has to be to read the name of a street.
fn named_from(way: Way) -> f64 {
    match way {
        Way::Motorway | Way::Trunk => 11.5,
        Way::Primary => 13.0,
        Way::Secondary => 14.0,
        Way::Tertiary => 15.0,
        Way::Minor => 15.5,
        _ => 16.5,
    }
}

struct Name {
    text: Box<str>,
    style: Style,
    color: usize,
    /// What it names, and the middle of its text.
    on: (i32, i32),
    at: (i32, i32),
    slant: i32,
    dot: bool,
    /// How long it can be, and all of where it is on the map.
    room: i32,
    around: Rect,
}

/// A name as it's drawn, and what is around it, so that it can be read on anything.
struct Sprite {
    w: i32,
    h: i32,
    ink: Box<[u8]>,
    halo: Box<[u8]>,
}

impl Sprite {
    fn new(text: &str, style: Style, slant: i32, scale: i32, fonts: &mut Fonts) -> Sprite {
        let edge = 3;
        let (w, h) = (fonts.width(style, text) + 2 * edge, style.line_height() + 2 * edge);
        let mut px = vec![0; (w * h * scale * scale) as usize];
        Canvas::sharp(&mut px, w, h, (w * scale) as usize, scale).text(fonts, style, edge, edge, 0xffffff, text);
        let (w, h) = (w * scale, h * scale);
        let (w, h, ink) = if slant == 0 { (w, h, px.into_iter().map(|p| p as u8).collect()) } else { turned(&px, w, h, slant) };
        // As if it was written with a thick pen first.
        let far = scale + scale / 2;
        let mut halo = vec![0u8; ink.len()];
        for y in 0..h {
            for x in 0..w {
                let a = ink[(y * w + x) as usize];
                if a < 40 {
                    continue;
                }
                for dy in -far..=far {
                    for dx in -far..=far {
                        let (x, y) = (x + dx, y + dy);
                        if dx * dx + dy * dy <= far * far + 1 && (0..w).contains(&x) && (0..h).contains(&y) {
                            let p = &mut halo[(y * w + x) as usize];
                            *p = (*p).max(a.saturating_add(40));
                        }
                    }
                }
            }
        }
        Sprite { w, h, ink: ink.into(), halo: halo.into() }
    }
}

/// This picture turned by so many degrees.
fn turned(px: &[u32], w: i32, h: i32, slant: i32) -> (i32, i32, Vec<u8>) {
    let (sin, cos) = turn(slant);
    let side = |a: i32, b: i32| ((a as i64 * cos.abs() + b as i64 * sin.abs()) / 4096) as i32 + 2;
    let (nw, nh) = (side(w, h), side(h, w));
    let at = |x: i64, y: i64| if (0..w as i64).contains(&x) && (0..h as i64).contains(&y) { (px[(y * w as i64 + x) as usize] & 255) as i64 } else { 0 };
    let mut out = Vec::with_capacity((nw * nh) as usize);
    for y in 0..nh as i64 {
        for x in 0..nw as i64 {
            // From the middles, in 1/256 pixel.
            let (dx, dy) = (2 * x + 1 - nw as i64, 2 * y + 1 - nh as i64);
            let (fx, fy) = ((dx * cos + dy * sin) / 32 + (w as i64 - 1) * 128, (dy * cos - dx * sin) / 32 + (h as i64 - 1) * 128);
            let (ix, iy, px, py) = (fx >> 8, fy >> 8, fx & 255, fy & 255);
            let top = at(ix, iy) * (256 - px) + at(ix + 1, iy) * px;
            let foot = at(ix, iy + 1) * (256 - px) + at(ix + 1, iy + 1) * px;
            out.push(((top * (256 - py) + foot * py) >> 16) as u8);
        }
    }
    (nw, nh, out)
}

/// The part of a map to keep a picture of, in its own pixels: all of it, or as much as the screen
/// has room for around what is in sight. Its size stays the same while the page scrolls.
fn in_sight(map: Rect, screen: Rect) -> Rect {
    let part = |from: i32, long: i32, room: i32| {
        let size = long.min(room);
        ((-from).clamp(0, long - size), size)
    };
    let ((x, w), (y, h)) = (part(map.x, map.w, screen.w), part(map.y, map.h, screen.h));
    Rect::new(x, y, w, h)
}

/// The picture of a map's ground.
#[derive(Default)]
struct Sheet {
    /// How large the whole world is in it, in pixels, and where its corner is in that.
    world: f64,
    at: (i64, i64),
    w: i32,
    h: i32,
    zoom: f64,
    /// The colour of the land, by which the looks differ.
    land: u32,
    /// Exactly as many as it has, because their number is what counts as its room.
    px: Box<[u32]>,
    /// Which tiles it was made from, and what there was for each.
    from: Vec<((TileId, i32), Option<TileId>)>,
    names: Vec<Name>,
    named: Option<(View, u64, i32)>,
}

impl Sheet {
    /// Show this now, with as little work as possible.
    fn follow(&mut self, view: &View, part: Rect, scale: i32, atlas: &mut Atlas, look: &MapLook, mut work: u32) {
        let world = view.world() * scale as f64;
        let (w, h) = (part.w, part.h);
        // Down to a whole pixel, so that what is there can stay.
        let corner = |middle: f64, long: i32, from: i32| (middle * world) as i64 - (long * scale) as i64 / 2 + from as i64;
        let at = (corner(view.x, view.w, part.x), corner(view.y, view.h, part.y));
        let from: Vec<_> = view.tiles().into_iter().map(|t| (t, atlas.source(t.0))).collect();
        let all = Rect::new(0, 0, w, h);
        let mut stale = vec![];
        if (self.world, self.w, self.h, self.land) != (world, w, h, look.land) || self.at.0.abs_diff(at.0) >= w as u64 || self.at.1.abs_diff(at.1) >= h as u64 {
            let long = (w * h) as usize;
            if self.px.len() == long {
                self.px.fill(look.land);
            } else {
                self.px = vec![look.land; long].into();
            }
            stale.push(all);
        } else {
            let (dx, dy) = ((at.0 - self.at.0) as i32, (at.1 - self.at.1) as i32);
            self.pull(dx, dy);
            let across = if dx > 0 { Rect::new(w - dx, 0, dx, h) } else { Rect::new(0, 0, -dx, h) };
            let down = if dy > 0 { Rect::new(0, h - dy, w, dy) } else { Rect::new(0, 0, w, -dy) };
            stale.extend([across, down]);
        }
        let old = core::mem::take(&mut self.from);
        (self.world, self.at, self.w, self.h, self.zoom, self.land) = (world, at, w, h, view.zoom, look.land);
        for (t, source) in &from {
            if old.iter().any(|(o, had)| o == t && had != source) {
                let n = (1u32 << t.0.z) as f64;
                stale.push(self.tile_at(t.0.x as i64 + t.1 as i64 * (1i64 << t.0.z), t.0.y as i64, world / n).intersect(&all));
            }
        }
        self.from = from;
        for r in stale.into_iter().filter(|r| !r.is_empty()) {
            self.render(r, view.depth(), scale, atlas, look, &mut work);
        }
    }

    /// Move what is in the picture.
    fn pull(&mut self, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        let (w, h) = (self.w, self.h);
        let keep = (w - dx.abs()) as usize;
        let row = |y: i32| if dy > 0 { y } else { h - 1 - y };
        for y in 0..h - dy.abs() {
            let to = row(y);
            let from = (to + dy) * w + dx.max(0);
            self.px.copy_within(from as usize..from as usize + keep, (to * w - dx.min(0)) as usize);
        }
    }

    /// Where a tile is, down to the pixel, so that neighbours touch and never overlap.
    fn tile_at(&self, x: i64, y: i64, side: f64) -> Rect {
        let edge = |i: i64, from: i64| ((i as f64 * side + 0.5 * if i < 0 { -1.0 } else { 1.0 }) as i64 - from).clamp(-100_000, 100_000) as i32;
        let (left, top) = (edge(x, self.at.0), edge(y, self.at.1));
        Rect::new(left, top, edge(x + 1, self.at.0) - left, edge(y + 1, self.at.1) - top)
    }

    fn render(&mut self, r: Rect, depth: u8, scale: i32, atlas: &mut Atlas, look: &MapLook, work: &mut u32) {
        let n = 1i64 << depth;
        let side = self.world / n as f64;
        let all = |from: i64, long: i32| (from as f64 / side) as i64 - 1..=((from + long as i64) as f64 / side) as i64 + 1;
        for y in all(self.at.1 + r.y as i64, r.h) {
            for x in all(self.at.0 + r.x as i64, r.w) {
                let whole = self.tile_at(x, y, side);
                let area = whole.intersect(&r);
                if area.is_empty() {
                    continue;
                }
                // In pieces, so that adding up what is covered never takes much memory.
                for area in pieces(area) {
                for row in self.px.chunks_mut(self.w as usize).skip(area.y as usize).take(area.h as usize) {
                    row[area.x as usize..][..area.w as usize].fill(if (0..n).contains(&y) { look.land } else { look.areas[Area::Water as usize] });
                }
                if !(0..n).contains(&y) {
                    continue;
                }
                let id = TileId { z: depth, x: x.rem_euclid(n) as u32, y: y as u32 };
                let Some((source, tile)) = atlas.best(id) else { continue };
                // Where the tile that this comes from begins, and how large it is.
                let up = depth - source.z;
                let long = side * (1u32 << up) as f64;
                let (sx, sy) = ((x >> up) as f64 * long, (y >> up) as f64 * long);
                let corner = |s: f64, at: i64, area: i32| (s * FINE as f64) as i64 - (at + area as i64) * FINE;
                let to = Drawn {
                    from: (corner(sx, self.at.0, area.x), corner(sy, self.at.1, area.y)),
                    size: (long / SIDE as f64 * (FINE << 20) as f64) as i64,
                    w: area.w,
                    h: area.h,
                    zoom: self.zoom,
                    scale: scale as f64,
                };
                let start = (area.y * self.w + area.x) as usize;
                to.tile(tile, &mut self.px[start..], self.w as usize, look, work);
                }
            }
        }
    }

    /// The picture as it was, closer or farther away than when it was made.
    fn grown(&self, view: &View, c: &mut Canvas, r: Rect, look: &MapLook) {
        let scale = c.scale();
        let r = r.times(scale);
        let world = view.world() * scale as f64;
        let part = self.world / world;
        // Where the corner of what shows is in the picture, in 1/65536 pixel.
        let fixed = |v: f64| (v * 65536.0) as i64;
        let left = fixed(((view.x * world - r.w as f64 / 2.0) * part) - self.at.0 as f64);
        let top = fixed(((view.y * world - r.h as f64 / 2.0) * part) - self.at.1 as f64);
        let step = fixed(part);
        let mut line = vec![look.land; r.w as usize];
        for y in 0..r.h {
            if !c.clip.intersect(&Rect::new(r.x, r.y + y, r.w, 1)).is_empty() {
                let from = (top + y as i64 * step) >> 16;
                line.fill(look.land);
                if (0..self.h as i64).contains(&from) {
                    let row = &self.px[from as usize * self.w as usize..][..self.w as usize];
                    let mut at = left;
                    for p in &mut line {
                        if let Some(from) = usize::try_from(at >> 16).ok().and_then(|x| row.get(x)) {
                            *p = *from;
                        }
                        at += step;
                    }
                }
                c.copy(r.x, r.y + y, &line);
            }
        }
    }
}

fn pieces(r: Rect) -> impl Iterator<Item = Rect> {
    const SIDE: usize = 512;
    let (right, foot) = (r.x + r.w, r.y + r.h);
    (r.y..foot).step_by(SIDE).flat_map(move |y| (r.x..right).step_by(SIDE).map(move |x| Rect::new(x, y, (right - x).min(SIDE as i32), (foot - y).min(SIDE as i32))))
}

/// Where the points of a tile are in a picture of this size.
struct Drawn {
    /// As `Ink` has them.
    from: (i64, i64),
    /// For each unit of the tile, a million times as fine.
    size: i64,
    w: i32,
    h: i32,
    zoom: f64,
    scale: f64,
}

/// How wide things are at these zooms, in units. Between them it grows evenly.
const ZOOMS: [f64; 7] = [5.0, 8.0, 11.0, 13.0, 15.0, 17.0, 20.0];

fn wide(way: Way, zoom: f64) -> f64 {
    let at: [f64; 7] = match way {
        Way::Motorway => [0.6, 1.2, 2.2, 3.5, 7.0, 16.0, 90.0],
        Way::Trunk => [0.4, 1.0, 2.0, 3.0, 6.0, 14.0, 80.0],
        Way::Primary => [0.0, 0.7, 1.6, 2.6, 5.5, 13.0, 75.0],
        Way::Secondary => [0.0, 0.0, 1.1, 2.0, 4.5, 11.0, 68.0],
        Way::Tertiary => [0.0, 0.0, 0.7, 1.6, 4.0, 10.0, 60.0],
        Way::Minor => [0.0, 0.0, 0.0, 0.9, 3.2, 8.5, 52.0],
        Way::Service => [0.0, 0.0, 0.0, 0.0, 1.6, 5.0, 30.0],
        Way::Path | Way::Track => [0.0, 0.0, 0.0, 0.4, 1.0, 1.8, 5.0],
        Way::Rail => [0.0, 0.0, 0.5, 0.8, 1.2, 1.8, 4.0],
        Way::River => [0.5, 0.8, 1.2, 1.8, 3.0, 6.0, 20.0],
        Way::Stream => [0.0, 0.0, 0.4, 0.7, 1.2, 2.5, 8.0],
        Way::Ferry => [0.0, 0.5, 0.7, 0.8, 1.0, 1.2, 1.5],
        Way::Taxiway => [0.0, 0.0, 0.8, 1.5, 4.0, 12.0, 80.0],
        Way::Runway => [0.0, 0.0, 2.0, 5.0, 14.0, 45.0, 300.0],
        Way::Country => [1.0, 1.3, 1.6, 2.0, 2.4, 3.0, 3.0],
        Way::Region => [0.5, 0.7, 1.0, 1.2, 1.5, 2.0, 2.0],
    };
    let i = ZOOMS.iter().rposition(|z| *z <= zoom).unwrap_or(0).min(ZOOMS.len() - 2);
    let part = ((zoom - ZOOMS[i]) / (ZOOMS[i + 1] - ZOOMS[i])).clamp(0.0, 1.0);
    let (a, b) = (at[i], at[i + 1]);
    // Twice as close is twice as wide, so what is between two of them curves.
    a + (b - a) * if b > 3.0 * a { part * part } else { part }
}

impl Drawn {
    fn tile(&self, tile: &Tile, px: &mut [u32], stride: usize, look: &MapLook, work: &mut u32) {
        let most = MOST_WORK.min(*work);
        if most == 0 {
            return;
        }
        let mut ink = Ink::new(self.w as usize, self.h as usize, most);
        let long = |n: i32| (n as i64 * self.size) >> 20;
        let fine = |n: f64| (n * FINE as f64) as i64;
        let at = |p: &[i16; 2]| (long(p[0] as i32) + self.from.0, long(p[1] as i32) + self.from.1);
        let near = |r: &[i16; 4], by: i64| {
            let ((x1, y1), (x2, y2)) = (at(&[r[0], r[1]]), at(&[r[2], r[3]]));
            x2 >= -by && y2 >= -by && x1 <= self.w as i64 * FINE + by && y1 <= self.h as i64 * FINE + by
        };
        for kind in tile.areas.chunk_by(|a, b| a.kind == b.kind) {
            let color = look.areas[kind[0].kind as usize];
            // Looking whether a part is here takes time too, also if it isn't.
            ink.spend(EACH_PART * kind.len() as u32);
            for part in kind.iter().filter(|p| near(&p.reach, 0)) {
                // Too small to be more than dust.
                let side = |a: i16, b: i16| b as i32 - a as i32;
                if long(side(part.reach[0], part.reach[2]).max(side(part.reach[1], part.reach[3]))) < FINE * 7 / 10 {
                    continue;
                }
                tile.lines(part).for_each(|l| ink.outline(l.iter().map(at)));
            }
            ink.dry(color, 256, px, stride);
            if kind[0].kind == Area::Building && self.zoom > 16.0 {
                ink.spend(EACH_PART * kind.len() as u32);
                for part in kind.iter().filter(|p| near(&p.reach, 2 * FINE)) {
                    tile.lines(part).for_each(|l| ink.line(l.iter().chain(l.first()).map(at), fine(self.scale.min(1.5)), None));
                }
                ink.dry(look.wall, 200, px, stride);
            }
        }
        let mut line = |kind: &[fos_map::Part<Way>], width: f64, dash: Option<(f64, f64)>, color: u32, px: &mut [u32]| {
            // Thinner than a pixel is a paler one.
            let width = width * self.scale;
            let strong = (width.min(1.0) * 256.0) as u32;
            let dash = dash.map(|(on, off)| (fine(on * self.scale), fine(off * self.scale)));
            let width = fine(width.max(1.0));
            ink.spend(EACH_PART * kind.len() as u32);
            for part in kind.iter().filter(|p| near(&p.reach, width)) {
                tile.lines(part).for_each(|l| ink.line(l.iter().map(at), width, dash));
            }
            ink.dry(color, strong, px, stride);
        };
        let kinds: Vec<_> = tile.ways.chunk_by(|a, b| a.kind == b.kind).filter(|k| wide(k[0].kind, self.zoom) > 0.05).collect();
        let grade = |way: Way| match way {
            Way::Motorway => 2,
            Way::Trunk | Way::Primary => 1,
            _ => 0,
        };
        for kind in kinds.iter().filter(|k| k[0].kind < Way::Path) {
            let width = wide(kind[0].kind, self.zoom);
            let (color, dash) = match kind[0].kind {
                Way::Ferry => (look.names[2], Some((4.0, 4.0))),
                Way::Taxiway | Way::Runway => (look.areas[Area::Paved as usize], None),
                _ => (look.areas[Area::Water as usize], None),
            };
            line(kind, width, dash, color, px);
        }
        // The edges of all roads come first, so that crossings are open.
        for kind in kinds.iter().filter(|k| k[0].kind.is_road()) {
            let width = wide(kind[0].kind, self.zoom);
            if width > 1.8 {
                line(kind, width + 1.6, None, look.edges[grade(kind[0].kind)], px);
            }
        }
        for kind in kinds.iter().filter(|k| (Way::Path..=Way::Motorway).contains(&k[0].kind)) {
            let way = kind[0].kind;
            let width = wide(way, self.zoom);
            let (above, below): (Vec<_>, Vec<_>) = kind.iter().filter(|p| near(&p.reach, fine((width + 3.0) * self.scale))).cloned().partition(|p| !p.below);
            let (color, dash) = match way {
                Way::Path | Way::Track => (look.path, Some((3.0, 2.0))),
                Way::Rail => (look.rail, None),
                _ if width < 1.8 => (look.edges[grade(way)], None),
                _ => (look.roads[grade(way)], None),
            };
            // A tunnel is only a hint of a road, and what is rail down there isn't on a map at all.
            if way.is_road() && !below.is_empty() {
                line(&below, width, dash, crate::canvas::mix(look.land, color, 150), px);
            }
            line(&above, width, dash, color, px);
            if way == Way::Rail && self.zoom > 14.5 {
                line(&above, width + 2.6, Some((1.0, 7.0)), look.rail, px);
            }
        }
        for kind in kinds.iter().filter(|k| k[0].kind >= Way::Region) {
            let dash = if kind[0].kind == Way::Region { Some((3.0, 3.0)) } else { None };
            line(kind, wide(kind[0].kind, self.zoom), dash, look.border, px);
        }
        *work -= most - ink.work;
    }
}

fn look(light: bool) -> MapLook {
    if light { MapLook::LIGHT } else { MapLook::DARK }
}

/// Draw one without its names. The store is with the fonts, which are what else drawing keeps.
pub(crate) fn draw_ground(c: &mut Canvas, fonts: &mut Fonts, r: Rect, name: &str, view: &View, still: bool, light: bool) {
    if let Some(m) = fonts.maps.as_mut().filter(|_| c.shows(&r)) {
        m.ground(name, view, still, c, r, &look(light));
    }
}

/// Draw only its names, which are above what is drawn on it.
pub(crate) fn draw_names(c: &mut Canvas, fonts: &mut Fonts, r: Rect, name: &str, view: &View, light: bool) {
    if let Some(mut m) = fonts.maps.take_if(|_| c.shows(&r)) {
        m.names(name, view, fonts, c, r, &look(light));
        fonts.maps = Some(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 300, 200);

    fn drawn(fonts: &mut Fonts, r: Rect, view: &View) -> Vec<u32> {
        let mut px = vec![0; (SCREEN.w * SCREEN.h) as usize];
        fonts.maps().picture([("map", r)].into_iter(), SCREEN);
        draw_ground(&mut Canvas::new(&mut px, SCREEN.w, SCREEN.h, SCREEN.w as usize), fonts, r, "map", view, true, false);
        px
    }

    /// A view can make its map as large as it likes. What is kept has the size of the screen, and
    /// looks the same as if it was all there.
    #[test]
    fn a_picture_is_never_larger_than_the_screen() {
        let mut fonts = Fonts::new();
        let spot = Spot { lat: 54.0, lon: 8.0, zoom: 6.0 };
        for (w, h) in [(280, 150_000), (150_000, 100), (4000, 4000), (280, 500)] {
            let view = View::new(spot, w, h);
            fonts.maps().show(view);
            for part in [0, 1, 30, 31, 50, 99, 100] {
                // From its start to its end.
                let r = Rect::new(-(w - SCREEN.w).max(0) / 100 * part, -(h - SCREEN.h).max(0) / 100 * part, w, h);
                let scrolled = drawn(&mut fonts, r, &view);
                let sheet = &fonts.maps().sheets["map"];
                assert!(sheet.px.len() <= (SCREEN.w * SCREEN.h) as usize, "{} pixels", sheet.px.len());
                fonts.maps().sheets.clear();
                assert!(drawn(&mut fonts, r, &view) == scrolled, "{w} by {h} at {r:?}");
            }
        }
        // The place in the middle is there, wherever the picture begins.
        let small = drawn(&mut fonts, SCREEN, &View::new(spot, 300, 200));
        let large = drawn(&mut fonts, Rect::new(-1850, -1900, 4000, 4000), &View::new(spot, 4000, 4000));
        assert!(small == large && small.iter().any(|p| *p != small[0]));
    }

    #[test]
    fn only_the_first_names_are_kept() {
        let name = |i: usize| Name { text: alloc::format!("{i}").into(), style: Style::BODY, color: 0, on: (0, 0), at: (0, 0), slant: 0, dot: false, room: 0, around: SCREEN };
        let first = |i: usize| ((i * 7919 % 251) as u8, (i * 31 % 17) as u8);
        let mut wanted = Wanted::default();
        for i in 0..50_000 {
            if wanted.takes(first(i)) {
                wanted.add(first(i), name(i));
            }
            assert!(wanted.names.len() < 2 * TRIED);
        }
        let mut all: Vec<_> = (0..50_000).map(|i| (first(i), alloc::format!("{i}"))).collect();
        all.sort_by_key(|a| a.0);
        assert!(wanted.best().into_iter().map(|(f, n)| (f, String::from(n.text))).eq(all.into_iter().take(TRIED)), "the same as if all were kept");
    }
}
