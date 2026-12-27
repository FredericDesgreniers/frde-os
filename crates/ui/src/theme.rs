/// Design tokens. Components only ever use these, never raw colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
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
}

impl Theme {
    pub const NAMES: [&'static str; 2] = ["dark", "light"];

    pub const DARK: Theme = Theme {
        bg: 0x121413,
        surface: 0x1a1d1b,
        raised: 0x262a27,
        border: 0x363c38,
        text: 0xe9ece8,
        muted: 0x9fa89f,
        accent: 0xf2b84b,
        on_accent: 0x1c1405,
        good: 0x7fcf9a,
        warn: 0xf0b35a,
        bad: 0xf58d80,
    };
    pub const LIGHT: Theme = Theme {
        bg: 0xf3f4f1,
        surface: 0xffffff,
        raised: 0xe8eae5,
        border: 0xcdd2ca,
        text: 0x1b1f1c,
        muted: 0x555e56,
        accent: 0x8a5a00,
        on_accent: 0xffffff,
        good: 0x1c6b3a,
        warn: 0x855300,
        bad: 0xab2f22,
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

    pub fn named(name: &str) -> Theme {
        if name == "light" { Self::LIGHT } else { Self::DARK }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn every_text_colour_is_readable_on_every_background() {
        for t in [Theme::DARK, Theme::LIGHT] {
            for bg in [t.bg, t.surface, t.raised] {
                for fg in [t.text, t.muted, t.accent, t.good, t.warn, t.bad] {
                    assert!(contrast(fg, bg) >= 4.5, "{fg:06x} on {bg:06x}: {:.2}", contrast(fg, bg));
                }
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.5);
        }
    }
}
