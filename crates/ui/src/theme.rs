use crate::see_through;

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
    pub sky: [u32; 3],
    pub hills: [u32; 3],
}

impl Theme {
    pub const NAMES: [&'static str; 2] = ["dark", "light"];

    pub const DARK: Theme = Theme {
        bg: 0x111a19,
        surface: 0x1a2624,
        raised: 0x293735,
        border: 0x3d4c49,
        text: 0xf1f3ef,
        muted: 0xb9c2bb,
        accent: 0xf2b84b,
        on_accent: 0x1c1405,
        good: 0x8fdcaa,
        warn: 0xf4bd6c,
        bad: 0xffaa9e,
        card: see_through(0x16211f, 38),
        edge: see_through(0xffffff, 86),
        control: see_through(0xffffff, 89),
        well: see_through(0x000000, 72),
        glass: see_through(0x44534f, 52),
        rim: see_through(0xffffff, 55),
        limit: 52,
        light: false,
        lamp: 0xf2b84b,
        sky: [0x0e1a1e, 0x24403d, 0x57482f],
        hills: [0x1e3836, 0x172b29, 0x101f1d],
    };
    pub const LIGHT: Theme = Theme {
        bg: 0xf0f4f2,
        surface: 0xffffff,
        raised: 0xe2e9e6,
        border: 0xc3cfca,
        text: 0x16201d,
        muted: 0x46524d,
        accent: 0x6e4600,
        on_accent: 0xffffff,
        good: 0x14562d,
        warn: 0x6e4600,
        bad: 0x8f2318,
        card: see_through(0xffffff, 38),
        edge: see_through(0x0c2a24, 88),
        control: see_through(0x0c2a24, 92),
        well: see_through(0xffffff, 40),
        glass: see_through(0xffffff, 50),
        rim: see_through(0xffffff, 15),
        limit: 34,
        light: true,
        lamp: 0xffd78c,
        sky: [0xdbe8e8, 0xe4edea, 0xf6e6c8],
        hills: [0xcfe0db, 0xc3d7d1, 0xb8cfc8],
    };

    /// A colour as an app writes it. Tones follow the theme.
    pub fn color(&self, name: &str) -> Option<u32> {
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

    /// How strongly the agent's light shines while it works.
    pub const fn glow(&self) -> u32 {
        if self.light { 200 } else { 64 }
    }

    /// Behind selected text.
    pub fn marked(&self) -> u32 {
        see_through(self.text, 72)
    }

    pub fn named(name: &str) -> Theme {
        if name == "light" { Self::LIGHT } else { Self::DARK }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpaper;
    extern crate std;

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
                for bg in [wall, card, on(card, t.control), on(card, t.well)] {
                    for fg in [t.text, t.muted, t.accent, t.good, t.warn, t.bad] {
                        assert!(contrast(fg, bg) >= 4.5, "{fg:06x} on {bg:06x}, wall {wall:06x}: {:.2}", contrast(fg, bg));
                    }
                }
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.5);
        }
    }

    /// Apps can put any picture under the glass.
    #[test]
    fn glass_is_readable_over_anything() {
        for t in [Theme::DARK, Theme::LIGHT] {
            for under in [0xffffff, 0x000000, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff, 0x808080] {
                let mut px = std::vec![under; 200 * 100];
                crate::Canvas::new(&mut px, 200, 100, 200).glass(crate::Rect::new(20, 20, 160, 60), 27, &t);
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
