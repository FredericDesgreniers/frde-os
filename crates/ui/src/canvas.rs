use alloc::{collections::BTreeMap, vec::Vec};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub font: Font,
    pub size: u8,
}
impl Style {
    pub const CAPTION: Style = Style { font: Font::Regular, size: 13 };
    pub const BODY: Style = Style { font: Font::Regular, size: 15 };
    pub const STRONG: Style = Style { font: Font::Semibold, size: 15 };
    pub const HEADING: Style = Style { font: Font::Semibold, size: 20 };
    pub const FIGURE: Style = Style { font: Font::Semibold, size: 28 };
    pub const MONO: Style = Style { font: Font::Mono, size: 13 };

    pub const fn line_height(self) -> i32 {
        let s = self.size as i32;
        s + s / 2 - s / 10
    }
}

struct Glyph {
    w: i32,
    h: i32,
    left: i32,
    top: i32,
    /// Advance in 1/64 pixel.
    advance: i32,
    coverage: Vec<u8>,
}

pub struct Fonts {
    faces: [fontdue::Font; 3],
    cache: BTreeMap<(Font, u8, char), Glyph>,
    icons: BTreeMap<(&'static str, i32), Vec<u8>>,
    /// How many styles `warm` has prepared.
    warmed: usize,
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
            icons: BTreeMap::new(),
            warmed: 0,
        }
    }

    fn glyph(&mut self, style: Style, c: char) -> &Glyph {
        let face = &self.faces[style.font as usize];
        // Everything the font lacks shares one placeholder, which also bounds the cache.
        let c = if c == ' ' || face.lookup_glyph_index(c) != 0 { c } else { '\u{0}' };
        self.cache.entry((style.font, style.size, c)).or_insert_with(|| {
            let (m, coverage) = face.rasterize(c, style.size as f32);
            Glyph {
                w: m.width as i32,
                h: m.height as i32,
                left: m.xmin,
                top: m.height as i32 + m.ymin,
                advance: (m.advance_width * 64.0) as i32,
                coverage,
            }
        })
    }

    /// The coverage of an icon, as a square. There are only so many sizes.
    pub(crate) fn icon(&mut self, name: &'static str, size: i32) -> &[u8] {
        self.icons.entry((name, size)).or_insert_with(|| crate::draw::icon(name, size))
    }

    /// Prepare the common characters of one more style, so that nothing
    /// stutters on first use. Says whether there was one.
    pub fn warm(&mut self) -> bool {
        use Style as S;
        let styles = [S::BODY, S::CAPTION, S::STRONG, S::HEADING, S::FIGURE, S::MONO];
        let Some(style) = styles.get(self.warmed) else { return false };
        self.warmed += 1;
        (' '..='~').for_each(|c| {
            self.glyph(*style, c);
        });
        true
    }

    pub fn width(&mut self, style: Style, text: &str) -> i32 {
        let units: i32 = text.chars().map(|c| self.glyph(style, c).advance).sum();
        (units + 63) >> 6
    }

    /// Advance of one character in 1/64 pixel.
    pub fn advance(&mut self, style: Style, c: char) -> i32 {
        self.glyph(style, c).advance
    }
}

/// A clipped view onto a 32-bit XRGB framebuffer.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub stride: usize,
    pub size: Rect,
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
    pub fn new(pixels: &'a mut [u32], width: i32, height: i32, stride: usize) -> Self {
        assert!(width >= 0 && height >= 0 && width as usize <= stride);
        assert!(pixels.len() >= stride * height as usize);
        let size = Rect::new(0, 0, width, height);
        Canvas { pixels, stride, size, clip: size }
    }

    /// Draw with everything outside `r` protected. Nested clips only shrink.
    pub fn clipped<R>(&mut self, r: Rect, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.clip;
        self.clip = old.intersect(&r);
        let out = f(self);
        self.clip = old;
        out
    }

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

    /// Part of a row, as it is.
    pub fn copy(&mut self, x: i32, y: i32, from: &[u32]) {
        let clip = self.clip;
        let row = self.row(x, y, from.len() as i32);
        let skip = (clip.x - x).max(0) as usize;
        row.copy_from_slice(&from[skip.min(from.len())..][..row.len()]);
    }

    /// Part of a row, `part` of the way from `a` to `b`, in 1/256.
    pub fn fade(&mut self, x: i32, y: i32, a: &[u32], b: &[u32], part: u32) {
        let most = a.len().min(b.len());
        let skip = ((self.clip.x - x).max(0) as usize).min(most);
        let row = self.row(x, y, most as i32);
        for (p, (a, b)) in row.iter_mut().zip(a[skip..].iter().zip(&b[skip..])) {
            *p = mix(*a, *b, part);
        }
    }

    pub fn read(&self, r: Rect) -> Vec<u32> {
        let r = r.intersect(&self.size);
        let mut out = Vec::with_capacity((r.w * r.h) as usize);
        for y in r.y..r.y + r.h {
            out.extend_from_slice(&self.pixels[y as usize * self.stride + r.x as usize..][..r.w as usize]);
        }
        out
    }

    /// Whether drawing here can change anything.
    pub fn shows(&self, r: &Rect) -> bool {
        !self.clip.intersect(r).is_empty()
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            self.span(r.x, y, r.w, color);
        }
    }

    fn span(&mut self, x: i32, y: i32, w: i32, color: u32) {
        let solid = 256 - (color >> 24);
        let row = self.row(x, y, w);
        if solid == 256 {
            row.fill(color);
        } else {
            row.iter_mut().for_each(|p| *p = mix(*p, color, solid));
        }
    }

    pub fn rounded(&mut self, r: Rect, radius: i32, color: u32) {
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            let from_edge = (y - r.y).min(r.y + r.h - 1 - y);
            if from_edge >= radius {
                self.span(r.x, y, r.w, color);
                continue;
            }
            for i in 0..radius {
                let a = (corner_coverage(radius, i, from_edge) * (256 - (color >> 24))) >> 8;
                self.blend(r.x + i, y, color, a);
                self.blend(r.x + r.w - 1 - i, y, color, a);
            }
            self.span(r.x + radius, y, r.w - 2 * radius, color);
        }
    }

    /// A line one pixel wide around a panel. A see-through one is brighter at
    /// the top, as if lit from above.
    pub fn outline(&mut self, r: Rect, radius: i32, color: u32) {
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        let solid = 256 - (color >> 24);
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            let from_edge = (y - r.y).min(r.y + r.h - 1 - y);
            let lit = if solid == 256 { 256 } else { (solid * (256 - (y - r.y).min(20) as u32 * 8)) >> 8 };
            for i in 0..radius.max(1).min(r.w) {
                let covered = if from_edge >= radius || radius == 0 {
                    if i == 0 { 256 } else { break }
                } else {
                    let inner = if i > 0 && from_edge > 0 { corner_coverage(radius - 1, i - 1, from_edge - 1) } else { 0 };
                    corner_coverage(radius, i, from_edge) - inner.min(corner_coverage(radius, i, from_edge))
                };
                self.blend(r.x + i, y, color, (covered * lit) >> 8);
                self.blend(r.x + r.w - 1 - i, y, color, (covered * lit) >> 8);
            }
            if from_edge == 0 {
                let side = radius.max(1);
                self.row(r.x + side, y, r.w - 2 * side).iter_mut().for_each(|p| *p = mix(*p, color, lit));
            }
        }
    }

    /// A straight line, `width` pixels thick, with smooth edges.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), width: i32, color: u32) {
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
        let size = style.size as i32;
        let baseline = y + (style.line_height() - size) / 2 + size - size / 6;
        let mut pen = x << 6;
        for c in text.chars() {
            let g = fonts.glyph(style, c);
            let (gx, gy) = (((pen + 32) >> 6) + g.left, baseline - g.top);
            let skip = (self.clip.x - gx).max(0) as usize;
            for y in gy.max(self.clip.y)..(gy + g.h).min(self.clip.y + self.clip.h) {
                let coverage = &g.coverage[((y - gy) * g.w) as usize..][..g.w as usize];
                for (p, a) in self.row(gx, y, g.w).iter_mut().zip(coverage.iter().skip(skip)) {
                    if *a != 0 {
                        *p = mix(*p, color, *a as u32 + (*a as u32 >> 7));
                    }
                }
            }
            pen += g.advance;
        }
        ((pen + 63) >> 6) - x
    }
}

/// How much of a corner pixel lies inside the circle, 0..=256, from 4x4 samples.
pub(crate) fn corner_coverage(radius: i32, x: i32, y: i32) -> u32 {
    let r = radius * 8;
    let mut hits = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            let dx = r - (x * 8 + sx * 2 + 1);
            let dy = r - (y * 8 + sy * 2 + 1);
            hits += (dx * dx + dy * dy <= r * r) as u32;
        }
    }
    hits * 16
}

#[cfg(test)]
mod tests {
    use super::*;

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
