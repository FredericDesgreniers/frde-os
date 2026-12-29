use crate::maps::Maps;
use fos_picture::{Album, Picture};
use alloc::{boxed::Box, collections::BTreeMap, vec, vec::Vec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = (self.x + self.w).min(o.x + o.w);
        let b = (self.y + self.h).min(o.y + o.h);
        Rect { x, y, w: (r - x).max(0), h: (b - y).max(0) }
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    /// The smallest rectangle around both. An empty one adds nothing.
    pub fn around(&self, o: &Rect) -> Rect {
        if self.is_empty() || o.is_empty() {
            return if o.is_empty() { *self } else { *o };
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }
    /// The same with every side this many times as long, as from units to pixels.
    pub fn times(&self, n: i32) -> Rect {
        Rect { x: self.x * n, y: self.y * n, w: self.w * n, h: self.h * n }
    }
    pub fn inset(&self, d: i32) -> Rect {
        Rect { x: self.x + d, y: self.y + d, w: (self.w - 2 * d).max(0), h: (self.h - 2 * d).max(0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Font {
    Regular,
    Semibold,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Style {
    pub font: Font,
    pub size: u8,
    /// Whether all digits are equally wide, so that numbers line up and a clock stands still.
    /// Between words, that would leave gaps.
    pub even: bool,
}
impl Style {
    /// The same, for this text: a number or a time gets even digits.
    pub fn about(self, text: &str) -> Style {
        // A single one has nothing to line up with, and would only look indented.
        let number = text.matches(|c: char| c.is_ascii_digit()).count() > 1 && !text.contains(char::is_alphabetic);
        Style { even: number && (self.size < 20 || text.contains(':')), ..self }
    }

    pub const CAPTION: Style = Style { font: Font::Regular, size: 13, even: false };
    pub const BODY: Style = Style { font: Font::Regular, size: 15, even: false };
    pub const STRONG: Style = Style { font: Font::Semibold, size: 15, even: false };
    pub const TITLE: Style = Style { font: Font::Semibold, size: 34, even: false };
    pub const MONO: Style = Style { font: Font::Mono, size: 13, even: false };

    /// Small text needs air between its lines, and large text looks torn apart by it.
    pub const fn line_height(self) -> i32 {
        let s = self.size as i32;
        if s < 20 { s + s / 2 - s / 10 } else { s + s / 5 }
    }

    /// From the top of a line to what its letters stand on. A sharper screen shows it at the same
    /// place, or words of two sizes in one row wouldn't stand on the same line there.
    pub(crate) const fn baseline(self) -> i32 {
        let size = self.size as i32;
        (self.line_height() - size) / 2 + size - size / 6
    }

    /// How much closer letters stand than in the font, in 1/64 pixel. It is drawn for small
    /// text, so the larger the text, the closer.
    const fn tracking(self) -> i32 {
        let thousandths = match (self.font, self.size) {
            (Font::Mono, _) | (_, ..=11) => 0,
            (_, ..=13) => 3,
            (_, ..=15) => 9,
            (_, ..=18) => 14,
            (_, ..=20) => 17,
            (_, ..=28) => 20,
            _ => 22,
        };
        (self.size as i32 * 64 * thousandths + 500) / 1000
    }
}

struct Glyph {
    w: i32,
    h: i32,
    left: i32,
    top: i32,
    coverage: Vec<u8>,
}

/// Letters can start at any third of a pixel, or they would stand unevenly.
const THIRDS: i32 = 3;

pub struct Fonts {
    faces: [fontdue::Font; 3],
    /// By font, size in pixels, which third of a pixel it starts at, and character.
    cache: BTreeMap<(Font, u16, u8, char), Glyph>,
    /// How far each character moves the pen, in 1/64 pixel.
    advances: BTreeMap<(Style, char), i32>,
    /// The same for each two characters of plain English after each other, by style. A page asks
    /// for tens of thousands, so these are only looked up.
    pairs: Vec<(Style, Vec<i16>)>,
    icons: BTreeMap<(&'static str, i32, i32), Vec<u8>>,
    /// How many styles `warm` has prepared.
    warmed: usize,
    /// What maps are drawn from. Only gone while that happens.
    pub(crate) maps: Option<Box<Maps>>,
    pictures: Album,
}

/// From a space to `~`, and none at all.
const PLAIN: usize = 96;
const UNKNOWN: i16 = i16::MIN;

/// What stands for a character that the font lacks, and for one that is never seen.
const LACKING: char = '\u{0}';
const NOTHING: char = '\u{200b}';

/// An empty box, so that it can be seen that there is something.
fn lacking(size: i32) -> Glyph {
    let (w, h, line) = ((size * 11 / 20).max(3), (size * 7 / 10).max(3), (size / 14).max(1));
    let edge = |i: i32| i % w < line || i % w >= w - line || i / w < line || i / w >= h - line;
    Glyph { w, h, left: size / 20, top: h, coverage: (0..w * h).map(|i| if edge(i) { 200 } else { 0 }).collect() }
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Self {
        let load = |b: &[u8]| {
            // Substitutions are for glyphs without a character of their own, which we never ask for.
            fontdue::Font::from_bytes(b, fontdue::FontSettings { scale: 24.0, load_substitutions: false, ..Default::default() })
                .expect("built-in font")
        };
        Fonts {
            faces: [
                load(include_bytes!("../../../assets/fonts/ui-regular.otf")),
                load(include_bytes!("../../../assets/fonts/ui-semibold.otf")),
                load(include_bytes!("../../../assets/fonts/mono.ttf")),
            ],
            cache: BTreeMap::new(),
            advances: BTreeMap::new(), pairs: Vec::new(),
            icons: BTreeMap::new(),
            warmed: 0,
            maps: None,
            pictures: Album::default(),
        }
    }

    /// What maps are drawn from, which is there from the first one on.
    pub fn maps(&mut self) -> &mut Maps {
        self.maps.get_or_insert_default()
    }

    /// The pictures from elsewhere that pages show.
    pub fn pictures(&mut self) -> &mut Album {
        &mut self.pictures
    }

    /// Everything the font lacks shares one placeholder, which also bounds the caches.
    fn known(&self, font: Font, c: char) -> char {
        match c {
            _ if c.is_control() || c.is_whitespace() => ' ',
            // These only say something about the characters around them.
            '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0000}'..='\u{e0fff}' => NOTHING,
            _ if self.faces[font as usize].lookup_glyph_index(c) != 0 => c,
            _ => LACKING,
        }
    }

    /// Whether there is a letter for all of this.
    pub(crate) fn can_write(&self, font: Font, text: &str) -> bool {
        text.chars().all(|c| self.known(font, c) != LACKING)
    }

    /// A letter `size` pixels large, moved right by so many thirds of a pixel.
    fn glyph(&mut self, font: Font, size: i32, third: i32, c: char) -> &Glyph {
        let c = self.known(font, c);
        let face = &self.faces[font as usize];
        self.cache.entry((font, size as u16, third as u8, c)).or_insert_with(|| {
            if c == LACKING {
                return lacking(size);
            }
            if c == NOTHING {
                return Glyph { w: 0, h: 0, left: 0, top: 0, coverage: Vec::new() };
            }
            // Three times as large, and then each pixel is the average of nine.
            let (m, fine) = face.rasterize(c, (size * THIRDS) as f32);
            let (fw, fh) = (m.width as i32, m.height as i32);
            if fw == 0 || fh == 0 {
                return Glyph { w: 0, h: 0, left: 0, top: 0, coverage: Vec::new() };
            }
            let (x, top) = (m.xmin + third, fh + m.ymin);
            let (left, high) = (x.div_euclid(THIRDS), -(-top).div_euclid(THIRDS));
            let (dx, dy) = (x - left * THIRDS, high * THIRDS - top);
            let (w, h) = ((dx + fw + THIRDS - 1) / THIRDS, (dy + fh + THIRDS - 1) / THIRDS);
            let mut sums = vec![0u32; (w * h) as usize];
            for (y, row) in fine.chunks(fw as usize).enumerate() {
                let start = (y as i32 + dy) / THIRDS * w;
                for (x, a) in row.iter().enumerate() {
                    sums[(start + (x as i32 + dx) / THIRDS) as usize] += *a as u32;
                }
            }
            Glyph { w, h, left, top: high, coverage: sums.iter().map(|s| (s / 9) as u8).collect() }
        })
    }

    /// The coverage of an icon, as a square. There are only so many sizes.
    pub(crate) fn icon(&mut self, name: &'static str, size: i32, degrees: i32) -> &[u8] {
        self.icons.entry((name, size, degrees)).or_insert_with(|| crate::draw::icon(name, size, degrees))
    }

    /// Prepare the common characters of one more style, so that nothing
    /// stutters on first use. Says whether there was one.
    pub fn warm(&mut self, scale: i32) -> bool {
        use Style as S;
        let styles = [S::BODY, S::CAPTION, S::STRONG, S::TITLE, S::MONO];
        let n = self.warmed;
        let Some(style) = styles.get(n / THIRDS as usize) else { return false };
        self.warmed += 1;
        (' '..='~').for_each(|c| {
            self.glyph(style.font, style.size as i32 * scale, n as i32 % THIRDS, c);
        });
        true
    }

    pub fn width(&mut self, style: Style, text: &str) -> i32 {
        (self.long(style, text) + 63) >> 6
    }

    /// How long a text is, in 1/64 pixel.
    pub(crate) fn long(&mut self, style: Style, text: &str) -> i32 {
        let mut before = None;
        text.chars().map(|c| self.step(style, before.replace(c), c)).fold(0, i32::saturating_add)
    }

    /// How far `c` moves the pen when it stands after another character, in 1/64 pixel.
    pub fn step(&mut self, style: Style, before: Option<char>, c: char) -> i32 {
        let place = |c: char| (' '..='~').contains(&c).then(|| c as usize - ' ' as usize);
        let (Some(b), Some(n)) = (before.map_or(Some(PLAIN - 1), place), place(c)) else { return self.measured(style, before, c) };
        let table = self.pairs.iter().position(|(s, _)| *s == style).unwrap_or_else(|| {
            self.pairs.push((style, vec![UNKNOWN; PLAIN * PLAIN]));
            self.pairs.len() - 1
        });
        let at = b * PLAIN + n;
        match self.pairs[table].1[at] {
            UNKNOWN => {
                let step = self.measured(style, before, c);
                self.pairs[table].1[at] = i16::try_from(step).unwrap_or(UNKNOWN);
                step
            }
            step => step.into(),
        }
    }

    fn measured(&mut self, style: Style, before: Option<char>, c: char) -> i32 {
        let face = &self.faces[style.font as usize];
        let size = style.size as f32;
        let digit = |c: char| c.is_ascii_digit() && style.even;
        let kern = match before {
            Some(b) if !(digit(b) && digit(c)) => face.horizontal_kern(b, c, size).unwrap_or(0.0),
            _ => 0.0,
        };
        let known = self.known(style.font, if digit(c) { '0' } else { c });
        let face = &self.faces[style.font as usize];
        let own = *self.advances.entry((style, known)).or_insert_with(|| match known {
            NOTHING => 0,
            LACKING => style.size as i32 * 42,
            _ => (face.metrics(known, size).advance_width * 64.0) as i32 - style.tracking(),
        });
        own + (kern * 64.0) as i32
    }

    /// Where a narrow digit stands in the space of a wide one, in 1/64 pixel.
    fn inset(&self, style: Style, c: char) -> i32 {
        if !c.is_ascii_digit() || !style.even {
            return 0;
        }
        let wide = |c| self.faces[style.font as usize].metrics(c, style.size as f32).advance_width;
        ((wide('0') - wide(c)) * 32.0) as i32
    }
}

/// A clipped view onto a 32-bit XRGB framebuffer.
///
/// Everything outside this crate counts in units that are as large on every
/// screen. On a sharp one, each is `scale` pixels wide and high.
pub struct Canvas<'a> {
    pub(crate) pixels: &'a mut [u32],
    pub(crate) stride: usize,
    /// In units.
    pub size: Rect,
    scale: i32,
    /// In pixels.
    pub(crate) clip: Rect,
}

/// A colour is 0xRRGGBB. The byte above that says how much of what's under it
/// shows through, so that plain colours are solid.
pub const fn see_through(color: u32, percent: u32) -> u32 {
    color | (percent * 255 / 100) << 24
}
/// For a panel that is only an outline.
pub(crate) const CLEAR: u32 = 0xff000000;

/// `a` of `over` and the rest of `under`, where all of it is 256.
pub(crate) fn mix(under: u32, over: u32, a: u32) -> u32 {
    // Two channels at once, and `under * (256 - a) + over * a` with one
    // multiplication. What wraps around on the way comes back.
    let part = |under: u32, over: u32| (under << 8).wrapping_add(over.wrapping_sub(under).wrapping_mul(a)) >> 8;
    let rb = part(under & 0xff00ff, over & 0xff00ff) & 0xff00ff;
    let g = part(under >> 8 & 0xff, over >> 8 & 0xff) << 8;
    rb | g
}

impl<'a> Canvas<'a> {
    /// One where a unit is a pixel.
    pub fn new(pixels: &'a mut [u32], width: i32, height: i32, stride: usize) -> Self {
        Self::sharp(pixels, width, height, stride, 1)
    }

    /// Width and height are in units, and the stride in pixels.
    pub fn sharp(pixels: &'a mut [u32], width: i32, height: i32, stride: usize, scale: i32) -> Self {
        assert!(width >= 0 && height >= 0 && scale > 0 && (width * scale) as usize <= stride);
        assert!(pixels.len() >= stride * (height * scale) as usize);
        let size = Rect::new(0, 0, width, height);
        Canvas { pixels, stride, size, scale, clip: size.times(scale) }
    }

    pub fn scale(&self) -> i32 {
        self.scale
    }

    /// Draw with everything outside `r` protected. Nested clips only shrink.
    pub fn clipped<R>(&mut self, r: Rect, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.clip;
        self.clip = old.intersect(&r.times(self.scale));
        let out = f(self);
        self.clip = old;
        out
    }

    /// Part of a row of pixels.
    pub(crate) fn row(&mut self, x: i32, y: i32, w: i32) -> &mut [u32] {
        let r = Rect::new(x, y, w, 1).intersect(&self.clip);
        if r.w == 0 || r.h == 0 {
            return &mut [];
        }
        let start = r.y as usize * self.stride + r.x as usize;
        &mut self.pixels[start..start + r.w as usize]
    }

    pub(crate) fn blend(&mut self, x: i32, y: i32, color: u32, a: u32) {
        if self.clip.contains(x, y) {
            let p = &mut self.pixels[y as usize * self.stride + x as usize];
            *p = mix(*p, color, a);
        }
    }

    /// Part of a row of pixels, as it is.
    pub(crate) fn copy(&mut self, x: i32, y: i32, from: &[u32]) {
        let clip = self.clip;
        let row = self.row(x, y, from.len() as i32);
        let skip = (clip.x - x).max(0) as usize;
        row.copy_from_slice(&from[skip.min(from.len())..][..row.len()]);
    }

    /// A picture in this place, in pixels. One that is smaller than that covers it with larger dots.
    pub(crate) fn picture(&mut self, at: Rect, p: &Picture) {
        let seen = self.clip.intersect(&at);
        let same = (p.w, p.h) == (at.w, at.h);
        for y in seen.y..seen.y + seen.h {
            let from = (y - at.y) as i64 * p.h as i64 / at.h as i64 * p.w as i64;
            let row = &p.px[from as usize..][..p.w as usize];
            if same && p.solid {
                self.copy(at.x, y, row);
                continue;
            }
            for x in seen.x..seen.x + seen.w {
                let dot = row[((x - at.x) as i64 * p.w as i64 / at.w as i64) as usize];
                self.blend(x, y, dot & 0xff_ffff, (255 - (dot >> 24)) * 256 / 255);
            }
        }
    }

    /// The pixels in this part of the picture, for `put` and `fade`.
    pub fn read(&self, r: Rect) -> Vec<u32> {
        let r = r.intersect(&self.size).times(self.scale);
        let mut out = Vec::with_capacity((r.w * r.h) as usize);
        // Nothing can be anywhere, also where there are no pixels.
        if r.w == 0 {
            return out;
        }
        for y in r.y..r.y + r.h {
            out.extend_from_slice(&self.pixels[y as usize * self.stride + r.x as usize..][..r.w as usize]);
        }
        out
    }

    /// Put back the part `r` of what `read(of)` gave, or of a whole picture where `of` is all of it.
    pub fn put(&mut self, r: Rect, of: Rect, from: &[u32]) {
        self.fade(r, of, from, from, 0);
    }

    /// The same, but `part` of the way from `a` to `b`, in 1/256.
    pub fn fade(&mut self, r: Rect, of: Rect, a: &[u32], b: &[u32], part: u32) {
        let of = of.intersect(&self.size).times(self.scale);
        let r = r.times(self.scale).intersect(&of).intersect(&self.clip);
        if r.w == 0 {
            return;
        }
        for y in r.y..r.y + r.h {
            let at = ((y - of.y) * of.w + r.x - of.x) as usize..;
            let (a, b) = (&a[at.clone()][..r.w as usize], &b[at][..r.w as usize]);
            let row = self.row(r.x, y, r.w);
            match part {
                0 => row.copy_from_slice(a),
                256 => row.copy_from_slice(b),
                _ => row.iter_mut().zip(a.iter().zip(b)).for_each(|(p, (a, b))| *p = mix(*a, *b, part)),
            }
        }
    }

    /// Let what was drawn in `r` fade into `under`, which `read(r)` gave before that. It's
    /// all there at `whole` and gone at `gone`, which are heights on the screen.
    pub fn melt(&mut self, r: Rect, under: &[u32], (whole, gone): (i32, i32)) {
        let n = self.scale;
        let of = r.intersect(&self.size).times(n);
        let seen = of.intersect(&self.clip);
        for y in seen.y..seen.y + seen.h {
            let part = ((y - whole * n) as i64 * 256 / ((gone - whole) * n) as i64).clamp(0, 256) as u32;
            // Gently at both ends.
            let part = (part * part * (768 - 2 * part)) >> 16;
            let from = &under[((y - of.y) * of.w + seen.x - of.x) as usize..][..seen.w as usize];
            if part > 0 {
                self.row(seen.x, y, seen.w).iter_mut().zip(from).for_each(|(p, u)| *p = mix(*p, *u, part));
            }
        }
    }

    /// The same across: it's all there at `whole` and gone at `gone`, from the left.
    pub fn melt_aside(&mut self, r: Rect, under: &[u32], (whole, gone): (i32, i32)) {
        let n = self.scale;
        let of = r.intersect(&self.size).times(n);
        let seen = of.intersect(&self.clip);
        for y in seen.y..seen.y + seen.h {
            let from = &under[((y - of.y) * of.w + seen.x - of.x) as usize..][..seen.w as usize];
            for (x, (p, u)) in (seen.x..).zip(self.row(seen.x, y, seen.w).iter_mut().zip(from)) {
                *p = mix(*p, *u, ((x - whole * n) * 256 / ((gone - whole) * n)).clamp(0, 256) as u32);
            }
        }
    }

    /// Draw something, and then put back what was in the corners of `r` outside of this radius.
    pub(crate) fn rounded_off<R>(&mut self, r: Rect, radius: i32, f: impl FnOnce(&mut Self) -> R) -> R {
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        let corners = [(r.x, r.y), (r.x + r.w - radius, r.y), (r.x, r.y + r.h - radius), (r.x + r.w - radius, r.y + r.h - radius)];
        let corners = corners.map(|(x, y)| Rect::new(x, y, radius, radius)).map(|c| (c, self.read(c)));
        let out = f(self);
        let (n, all) = (self.scale, r.times(self.scale));
        for (c, before) in &corners {
            let c = c.intersect(&self.size).times(n);
            for (i, old) in before.iter().enumerate() {
                let (x, y) = (c.x + i as i32 % c.w, c.y + i as i32 / c.w);
                let side = (x - all.x).min(all.x + all.w - 1 - x);
                let above = (y - all.y).min(all.y + all.h - 1 - y);
                self.blend(x, y, *old, 256 - corner_coverage(radius * n, side, above));
            }
        }
        out
    }

    /// Whether drawing here can change anything.
    pub fn shows(&self, r: &Rect) -> bool {
        !self.clip.intersect(&r.times(self.scale)).is_empty()
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        let r = r.times(self.scale);
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            self.span(r.x, y, r.w, color);
        }
    }

    fn span(&mut self, x: i32, y: i32, w: i32, color: u32) {
        let solid = 256 - (color >> 24);
        // Nothing to see. Even a little of it would show where it ends.
        if solid == 1 {
            return;
        }
        let row = self.row(x, y, w);
        if solid == 256 {
            row.fill(color);
        } else {
            row.iter_mut().for_each(|p| *p = mix(*p, color, solid));
        }
    }

    pub fn rounded(&mut self, r: Rect, radius: i32, color: u32) {
        let (r, radius) = (r.times(self.scale), radius.saturating_mul(self.scale));
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        if color >> 24 == 255 {
            return;
        }
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            let from_edge = (y - r.y).min(r.y + r.h - 1 - y);
            let mut side = 0;
            while side < radius && from_edge < radius {
                let covered = corner_coverage(radius, side, from_edge);
                if covered == 256 {
                    break;
                }
                let a = (covered * (256 - (color >> 24))) >> 8;
                self.blend(r.x + side, y, color, a);
                self.blend(r.x + r.w - 1 - side, y, color, a);
                side += 1;
            }
            self.span(r.x + side, y, r.w - 2 * side, color);
        }
    }

    /// A thin line around a panel. A see-through one is as fine as the screen can
    /// show, and brighter at the top, as if lit from above.
    pub fn outline(&mut self, r: Rect, radius: i32, color: u32) {
        self.lined(r, radius, color, 128);
    }

    /// Two lines around something, the outer one this far outside of it.
    pub fn ring(&mut self, r: Rect, radius: i32, out: i32, color: u32) {
        for by in out - 1..=out {
            self.outline(r.inset(-by), (radius + by).max(0), color);
        }
    }

    /// The same as `outline`, and `least` of 256 is how bright it is further down.
    pub(crate) fn lined(&mut self, r: Rect, radius: i32, color: u32, least: u32) {
        let solid = 256 - (color >> 24);
        let scale = self.scale;
        let thick = if solid == 256 { scale } else { 1 };
        let (r, radius) = (r.times(scale), radius.saturating_mul(scale));
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            let from_edge = (y - r.y).min(r.y + r.h - 1 - y);
            let lit = if solid == 256 { 256 } else { (solid * (256 - ((y - r.y) / scale).min(16) as u32 * (256 - least) / 16)) >> 8 };
            for i in 0..radius.max(thick).min(r.w) {
                let covered = if from_edge >= radius {
                    if i < thick || from_edge < thick { 256 } else { break }
                } else {
                    let inner = if i >= thick && from_edge >= thick { corner_coverage(radius - thick, i - thick, from_edge - thick) } else { 0 };
                    let outer = corner_coverage(radius, i, from_edge);
                    outer - inner.min(outer)
                };
                self.blend(r.x + i, y, color, (covered * lit) >> 8);
                self.blend(r.x + r.w - 1 - i, y, color, (covered * lit) >> 8);
            }
            if from_edge < thick {
                let side = radius.max(thick);
                self.row(r.x + side, y, r.w - 2 * side).iter_mut().for_each(|p| *p = mix(*p, color, lit));
            }
        }
    }

    /// A straight line, `width` pixels thick, with smooth edges.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), width: i32, color: u32) {
        let scale = self.scale;
        // A point is the middle of its unit.
        let at = |v: i32| v * scale + (scale - 1) / 2;
        let (from, to, width) = ((at(from.0), at(from.1)), (at(to.0), at(to.1)), width.saturating_mul(scale));
        let (dx, dy) = ((to.0 - from.0) as i64, (to.1 - from.1) as i64);
        let steep = dy.abs() > dx.abs();
        // Walk along the longer side, and fill across it.
        let ((a, a_end), (b, b_end)) = if steep { ((from.1, to.1), (from.0, to.0)) } else { ((from.0, to.0), (from.1, to.1)) };
        let ((a, b), (a_end, b_end)) = if a <= a_end { ((a, b), (a_end, b_end)) } else { ((a_end, b_end), (a, b)) };
        let long = (a_end - a).max(1) as i64;
        let length = ((dx * dx + dy * dy) as u128 * 65536).isqrt() as i64;
        // Thickness measured across, in 1/256 pixel.
        let across = (width.max(1) as i64 * length / long).max(256);
        let c = self.clip;
        let (low, high) = if steep { (c.y, c.y + c.h) } else { (c.x, c.x + c.w) };
        for p in a.max(low)..=a_end.min(high) {
            let middle = ((b as i64) << 8) + 128 + (b_end - b) as i64 * 256 * (p - a) as i64 / long;
            let (start, end) = (middle - across / 2, middle + across / 2);
            let (low, high) = if steep { (c.x, c.x + c.w) } else { (c.y, c.y + c.h) };
            for q in ((start >> 8) as i32).max(low)..=((end >> 8) as i32).min(high) {
                let q0 = (q as i64) << 8;
                let covered = (end.min(q0 + 256) - start.max(q0)).clamp(0, 256) as u32;
                let (x, y) = if steep { (q, p) } else { (p, q) };
                self.blend(x, y, color, (covered * (256 - (color >> 24))) >> 8);
            }
        }
    }

    pub fn panel(&mut self, r: Rect, radius: i32, border: u32, fill: u32) {
        if border == fill {
            self.rounded(r, radius, fill);
        } else if (border | fill) >> 24 == 0 {
            self.rounded(r, radius, border);
            self.rounded(r.inset(1), radius - 1, fill);
        } else {
            self.rounded(r, radius, fill);
            self.outline(r, radius, border);
        }
    }

    /// Draw one line of text with its box's top-left corner at `x, y`. Returns its width.
    pub fn text(&mut self, fonts: &mut Fonts, style: Style, x: i32, y: i32, color: u32, text: &str) -> i32 {
        let scale = self.scale;
        let size = style.size as i32 * scale;
        let baseline = (y + style.baseline()) * scale;
        // Light letters on something dark look thinner than dark ones on something light.
        let light = color & 0xff00 > 0x9000;
        let stronger = |a: u32| if light { a + ((a * (256 - a)) >> 10) } else { a };
        let mut pen = (x * scale) << 6;
        let mut before = None;
        for c in text.chars() {
            let step = fonts.step(style, before, c);
            // What brings two letters closer comes before the second.
            let kern = if before.is_some() { step - fonts.step(style, None, c) } else { 0 };
            before = Some(c);
            let at = ((pen + (kern + fonts.inset(style, c)) * scale) * THIRDS + 32) >> 6;
            let g = fonts.glyph(style.font, size, at.rem_euclid(THIRDS), c);
            let (gx, gy) = (at.div_euclid(THIRDS) + g.left, baseline - g.top);
            let skip = (self.clip.x - gx).max(0) as usize;
            for y in gy.max(self.clip.y)..(gy + g.h).min(self.clip.y + self.clip.h) {
                let coverage = &g.coverage[((y - gy) * g.w) as usize..][..g.w as usize];
                for (p, a) in self.row(gx, y, g.w).iter_mut().zip(coverage.iter().skip(skip)) {
                    if *a != 0 {
                        *p = mix(*p, color, stronger(*a as u32 + (*a as u32 >> 7)));
                    }
                }
            }
            pen += step * scale;
        }
        ((pen - ((x * scale) << 6)) / scale + 63) >> 6
    }
}

/// How much of a corner pixel lies inside the circle, 0..=256.
pub(crate) fn corner_coverage(radius: i32, x: i32, y: i32) -> u32 {
    // From the middle of the circle to that of the pixel, in half pixels.
    let (dx, dy) = ((2 * (radius - x) - 1) as i64, (2 * (radius - y) - 1) as i64);
    let far = (((dx * dx + dy * dy) as u64) << 14).isqrt() as i64;
    ((radius as i64 * 256 + 128 - far).clamp(0, 256)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever pastes a language that we have no letters for still sees that something is there.
    #[test]
    fn every_character_can_be_seen() {
        let mut fonts = Fonts::new();
        for font in [Font::Regular, Font::Semibold, Font::Mono] {
            for c in "aПриветΕλλάδαTiếngĐ日本ไทยعرب😀→".chars() {
                assert!(fonts.glyph(font, 15, 0, c).coverage.iter().any(|a| *a > 60), "{c} is drawn as nothing");
            }
            for c in "\n\t \u{3000}\u{200d}\u{fe0f}".chars() {
                assert!(fonts.glyph(font, 15, 0, c).coverage.iter().all(|a| *a == 0), "{c:?} is drawn");
            }
            // These have letters of their own, and what is missing has a box.
            assert!("ПриветΕλλάδαTiếngĐ".chars().all(|c| fonts.known(font, c) == c));
            assert_eq!(fonts.known(font, '日'), LACKING);
        }
        assert_eq!(fonts.width(Style::BODY, "a\u{200d}\u{fe0f}"), fonts.width(Style::BODY, "a"));
        assert!(fonts.width(Style::BODY, "日本") > 15);
    }

    #[test]
    fn mixing_is_exact() {
        for a in 0..=256 {
            for under in 0..=255 {
                for over in 0..=255 {
                    let want = (under * (256 - a) + over * a) >> 8;
                    let all = |c: u32| c << 16 | (255 - c) << 8 | c;
                    let other = ((255 - under) * (256 - a) + (255 - over) * a) >> 8;
                    assert_eq!(mix(all(under), all(over), a), want << 16 | other << 8 | want);
                }
            }
        }
    }
}
