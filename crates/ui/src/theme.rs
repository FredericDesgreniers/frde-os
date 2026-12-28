use crate::{canvas::mix, see_through};
use alloc::format;

/// What WCAG asks of normal text.
const READABLE: f32 = 4.5;
/// Black, but softer, for text on light colours.
const INK: u32 = 0x10110f;

/// Design tokens. Components only ever use these, never raw colours.
///
/// Glass is for the agent alone. Everything else sits on tinted cards below it,
/// so that it's always clear what is on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    // Solid colours, which apps can use by name.
    pub bg: u32,
    pub surface: u32,
    pub raised: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    /// What accent, good, warn and bad are where they fill something in. Words need
    /// more contrast than a bar or a button, which would look muddy in those.
    pub fills: [u32; 4],
    // See-through ones, which let the wallpaper come through.
    pub card: u32,
    pub edge: u32,
    pub control: u32,
    /// What you type into.
    pub well: u32,
    /// The agent's glass, and the light on its rim.
    pub glass: u32,
    pub rim: u32,
    /// How bright glass may get, or how far from white in a light theme.
    pub limit: u32,
    pub light: bool,
    /// The light the agent gives off while it works.
    pub lamp: u32,
    /// From the top down to the horizon.
    pub sky: [u32; 3],
    /// Where the sun is just below the horizon, and how strongly it shines, up to 256.
    pub dawn: (u32, u32),
    /// The farthest hill and the nearest one, with those between them mixed from both:
    /// the colour of the ridge, and of the mist at its foot.
    pub hills: [(u32, u32); 2],
    /// How dark the shadow under a card is. On something dark, light at its edge says the same.
    pub lift: u32,
}

impl Theme {
    pub const NAMES: [&'static str; 2] = ["dark", "light"];

    pub const DARK: Theme = Theme {
        bg: 0x0d181d,
        surface: 0x17252b,
        raised: 0x24363d,
        border: 0x3a4d55,
        text: 0xf3f6f6,
        muted: 0xbcc9cc,
        accent: 0xf4bc52,
        on_accent: 0x1c1405,
        good: 0x86dfa8,
        warn: 0xffbb8c,
        bad: 0xffb6ae,
        fills: [0xf2b84b, 0x3fcf7f, 0xf07a2b, 0xff6b5f],
        card: see_through(0x283d47, 8),
        edge: see_through(0xffffff, 86),
        control: see_through(0xffffff, 88),
        well: see_through(0x000000, 74),
        glass: see_through(0x5a6e76, 60),
        rim: see_through(0xffffff, 52),
        limit: 52,
        light: false,
        lamp: 0xf2b84b,
        sky: [0x0a1218, 0x10232b, 0x142e38],
        dawn: (0x2f6a70, 20),
        hills: [(0x122a34, 0x152f39), (0x0a151b, 0x060f14)],
        lift: 0,
    };
    pub const LIGHT: Theme = Theme {
        bg: 0xeef3f5,
        surface: 0xffffff,
        raised: 0xe3eaed,
        border: 0xc3ced3,
        text: 0x12191c,
        muted: 0x3f4b51,
        accent: 0x7a4900,
        on_accent: 0x1c1405,
        good: 0x095c32,
        warn: 0x963300,
        bad: 0x9f2019,
        fills: [0xf5a524, 0x2fbd6b, 0xf28a2e, 0xee5a4c],
        card: see_through(0xffffff, 12),
        edge: see_through(0x0c2a34, 88),
        control: see_through(0x0c2a34, 90),
        well: see_through(0xffffff, 30),
        glass: see_through(0xffffff, 50),
        rim: see_through(0xffffff, 15),
        limit: 34,
        light: true,
        lamp: 0xffd78c,
        sky: [0xbcd4e6, 0xd6e5ee, 0xf3ece2],
        dawn: (0xffe2bd, 170),
        hills: [(0xd0e1ea, 0xdfeaee), (0xb0cdd9, 0xbfd8e0)],
        lift: 13,
    };

    /// A colour as an app writes it, for something that is filled in. Tones follow the theme.
    pub fn fill(&self, name: &str) -> Option<u32> {
        let (tone, part) = name.split_once('/').map_or((name, None), |(tone, part)| (tone, Some(part)));
        let Some(i) = ["accent", "good", "warn", "bad"].iter().position(|t| *t == tone) else { return self.color(name) };
        let same = format!("#{:06x}{}{}", self.fills[i], if part.is_some() { "/" } else { "" }, part.unwrap_or(""));
        self.color(&same)
    }

    /// The same for words.
    pub fn color(&self, name: &str) -> Option<u32> {
        // `blue/20` is 20% of it, over whatever is there.
        if let Some((name, part)) = name.split_once('/') {
            let part = part.trim_end_matches('%').parse::<u32>().ok().filter(|p| *p <= 100)?;
            let color = self.color(name)?;
            let solid = 255 - (color >> 24);
            return Some((color & 0xffffff) | (255 - solid * part / 100) << 24);
        }
        if let Some(hex) = name.strip_prefix('#') {
            let n = u32::from_str_radix(hex, 16).ok()?;
            return match hex.len() {
                // Each digit stands for two.
                3 => Some((((n >> 8) & 15) * 17) << 16 | (((n >> 4) & 15) * 17) << 8 | ((n & 15) * 17)),
                6 => Some(n),
                8 => Some(n >> 8),
                _ => None,
            };
        }
        Some(match name {
            "normal" | "text" => self.text,
            "muted" => self.muted,
            "accent" => self.accent,
            "good" => self.good,
            "warn" => self.warn,
            "bad" => self.bad,
            "background" => self.bg,
            "card" => self.card,
            "control" => self.control,
            "edge" => self.edge,
            "clear" | "transparent" => see_through(self.bg, 100),
            "surface" => self.surface,
            "raised" => self.raised,
            "border" => self.border,
            "black" => 0x000000,
            "white" => 0xffffff,
            "gray" | "grey" => 0x808080,
            "red" => 0xe5484d,
            "orange" => 0xf0883e,
            "yellow" => 0xf5d90a,
            "green" => 0x46a758,
            "lime" => 0x99d52a,
            "teal" => 0x12a594,
            "cyan" => 0x05a2c2,
            "blue" => 0x3e8bff,
            "purple" => 0x8e4ec6,
            "magenta" | "pink" => 0xe93d82,
            "brown" => 0xad7f58,
            _ => return None,
        })
    }

    /// This colour where it can be read on `bg`, and otherwise the nearest that can:
    /// darker or lighter, whichever contrasts more. Whoever picks two colours, the
    /// words on them stay readable.
    pub fn readable(&self, color: u32, bg: u32) -> u32 {
        let (color, bg) = (color & 0xffffff, bg & 0xffffff);
        if contrast(color, bg) >= READABLE {
            return color;
        }
        let end = match contrast(0, bg) > contrast(0xffffff, bg) {
            true if contrast(INK, bg) >= READABLE => INK,
            true => 0,
            false => 0xffffff,
        };
        // Our own text colour has no hue to keep.
        if color == self.text || color == self.on_accent {
            return end;
        }
        (1..8).map(|i| mix(color, end, i * 32)).find(|c| contrast(*c, bg) >= READABLE).unwrap_or(end)
    }

    /// How strongly the agent's light shines while it works.
    pub const fn glow(&self) -> u32 {
        if self.light { 200 } else { 50 }
    }

    /// Behind selected text.
    pub fn marked(&self) -> u32 {
        see_through(self.text, 72)
    }

    pub fn named(name: &str) -> Theme {
        if name == "light" { Self::LIGHT } else { Self::DARK }
    }
}

/// What a map is made of. Quiet, so that what someone puts on it stands out.
pub(crate) struct MapLook {
    /// By `fos_map::Area`, in its order.
    pub areas: [u32; 14],
    pub land: u32,
    /// Around a building.
    pub wall: u32,
    /// Streets, those between places, and motorways, and then the edges of each.
    pub roads: [u32; 3],
    pub edges: [u32; 3],
    pub rail: u32,
    pub path: u32,
    pub border: u32,
    /// The names of places, streets, water, and everything else.
    pub names: [u32; 4],
    /// Around each name.
    pub halo: u32,
}

impl MapLook {
    pub const DARK: MapLook = MapLook {
        areas: [0x1a2831, 0x1d2a34, 0x202b33, 0x1a2a26, 0x1b3029, 0x18332a, 0x2c2d27, 0x252e33, 0x2c3e49, 0x1e3a30, 0x0c2e43, 0x22303a, 0x1f2c35, 0x263640],
        land: 0x16232b,
        wall: 0x324550,
        roads: [0x334651, 0x4a5b62, 0x71673f],
        edges: [0x121c23, 0x121c23, 0x151b1c],
        rail: 0x43535d,
        path: 0x384a53,
        border: 0x7d8f9d,
        names: [0xe3eaec, 0xb9c6cb, 0x86bcd6, 0xaebbc0],
        halo: 0x111b21,
    };
    pub const LIGHT: MapLook = MapLook {
        areas: [0xecebe6, 0xe9e7ea, 0xf0e9e2, 0xeef0df, 0xd6e9ca, 0xc6e1b8, 0xf3e9ca, 0xe5e2dd, 0xf8fcfe, 0xbfe2ba, 0xabd4ea, 0xeae7e2, 0xe6e6ed, 0xdfdbd3],
        land: 0xf4f2ed,
        wall: 0xcdc7bc,
        roads: [0xffffff, 0xfdeebb, 0xf8cd7e],
        edges: [0xd8d3c9, 0xdcc88c, 0xd9a552],
        rail: 0xbab5b0,
        path: 0xc6baa8,
        border: 0x8f859f,
        names: [0x2c3236, 0x565249, 0x2f6d92, 0x665d52],
        halo: 0xfaf9f6,
    };
}

/// How much light each value of a channel gives. A table, because there is no
/// `powf` without an operating system.
const LIGHT: [f32; 256] = {
    let mut out = [0.0; 256];
    let mut i = 0;
    while i < 256 {
        let v = i as f32 / 255.0;
        out[i] = if v <= 0.04045 {
            v / 12.92
        } else {
            // v^2.4 is v^2 times the fifth root of v^2, which Newton finds.
            let v = (v + 0.055) / 1.055;
            let square = v * v;
            let (mut root, mut n) = (1.0, 0);
            while n < 24 {
                root = (4.0 * root + square / (root * root * root * root)) / 5.0;
                n += 1;
            }
            square * root
        };
        i += 1;
    }
    out
};

pub(crate) fn contrast(a: u32, b: u32) -> f32 {
    let of = |c: u32| 0.2126 * LIGHT[(c >> 16 & 255) as usize] + 0.7152 * LIGHT[(c >> 8 & 255) as usize] + 0.0722 * LIGHT[(c & 255) as usize];
    let (a, b) = (of(a), of(b));
    (if a > b { a } else { b } + 0.05) / (if a > b { b } else { a } + 0.05)
}

/// For small pictures of screens and the like. Deep enough for white on them, and as strong as each other, so that none stands out.
pub const FACES: [(&str, &str); 7] = [
    ("#3f7cf0", "#2c62d2"),
    ("#178f7e", "#0f7466"),
    ("#8a5fee", "#7046d2"),
    ("#cc4a76", "#b33a61"),
    ("#bf5f1c", "#a34d10"),
    ("#368d52", "#277241"),
    ("#58788f", "#446177"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpaper;
    extern crate std;

    /// Any two colours that a model picks.
    #[test]
    fn text_is_readable_on_any_colour() {
        for t in [Theme::DARK, Theme::LIGHT] {
            for i in 0..4096u32 {
                let of = |n: u32| ((n >> 8 & 15) * 0x110000) | ((n >> 4 & 15) * 0x1100) | ((n & 15) * 0x11);
                for color in [t.text, t.muted, t.accent, of(i.wrapping_mul(1237) & 4095)] {
                    let (bg, text) = (of(i), t.readable(color, of(i)));
                    assert!(super::contrast(text, bg) >= READABLE && contrast(text, bg) >= 4.49, "{text:06x} for {color:06x} on {bg:06x}");
                }
            }
        }
    }

    fn luminance(c: u32) -> f64 {
        let ch = |s: u32| {
            let v = ((c >> s) & 255) as f64 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }
    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn on(bg: u32, over: u32) -> u32 {
        let mut px = [bg];
        crate::Canvas::new(&mut px, 1, 1, 1).fill(crate::Rect::new(0, 0, 1, 1), over);
        px[0] & 0xffffff
    }

    #[test]
    fn every_text_colour_is_readable_on_every_background() {
        for t in [Theme::DARK, Theme::LIGHT] {
            let mut walls = wallpaper(&t, 320, 200);
            // With the agent at work, its light is behind everything.
            crate::Canvas::new(&mut walls, 320, 200, 320).glow(crate::Rect::new(0, 0, 320, 400), t.lamp, t.glow());
            walls.extend(wallpaper(&t, 320, 200));
            walls.sort();
            walls.dedup();
            walls.extend([t.bg, t.surface, t.raised]);
            for wall in walls {
                let card = on(wall, t.card);
                for bg in [wall, card, on(card, t.control), on(card, t.well), on(wall, t.well)] {
                    for fg in [t.text, t.muted, t.accent, t.good, t.warn, t.bad] {
                        assert!(contrast(fg, bg) >= 4.5, "{fg:06x} on {bg:06x}, wall {wall:06x}: {:.2}", contrast(fg, bg));
                    }
                }
            }
            assert!(contrast(t.on_accent, t.fills[0]) >= 4.5);
        }
    }

    /// A card in the dark has no shadow, so its own colour has to set it apart from the hills.
    #[test]
    fn a_card_stands_out_from_the_wallpaper() {
        for wall in wallpaper(&Theme::DARK, 320, 200) {
            let card = on(wall, Theme::DARK.card);
            assert!(contrast(card, wall) >= 1.15, "{card:06x} on {wall:06x}: {:.2}", contrast(card, wall));
        }
    }

    /// Apps can put any picture under the glass.
    #[test]
    fn glass_is_readable_over_anything() {
        for t in [Theme::DARK, Theme::LIGHT] {
            for under in [0xffffff, 0x000000, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff, 0x808080] {
                let mut px = std::vec![under; 200 * 100];
                crate::Canvas::new(&mut px, 200, 100, 200).glass(crate::Rect::new(20, 20, 160, 60), 27, 256, &t);
                for x in 50..150 {
                    let bg = px[50 * 200 + x];
                    for bg in [bg, on(bg, t.control)] {
                        for fg in [t.text, t.muted, t.accent, t.good, t.warn, t.bad] {
                            assert!(contrast(fg, bg) >= 4.5, "{fg:06x} on {bg:06x}, over {under:06x}: {:.2}", contrast(fg, bg));
                        }
                    }
                }
            }
        }
    }
}
