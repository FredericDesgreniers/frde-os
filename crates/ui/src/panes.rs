//! What tells panes beside each other apart.
use crate::{Canvas, Rect, Theme};

/// How long and how thick a grip is.
const LONG: i32 = 44;
const THICK: i32 = 4;

impl Canvas<'_> {
    /// Between two panes: where a hand can take hold to move the edge. `down` is one that moves up and down.
    pub fn grip(&mut self, r: Rect, down: bool, held: bool, t: &Theme) {
        let (w, h) = if down { (LONG, THICK) } else { (THICK, LONG) };
        let at = Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h);
        self.rounded(at, THICK / 2, if held { t.text } else { t.muted | 0x9000_0000 });
    }

    /// Around the pane that has the focus.
    pub fn pane(&mut self, r: Rect, t: &Theme) {
        self.ring(r.inset(3), 14, 0, t.border);
    }
}
