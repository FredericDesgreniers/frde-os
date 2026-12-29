//! Extensions: apps that a build offers. Once installed, one is like any other
//! app: its code is in the log, and an agent can change it. So a machine keeps
//! the ones it has, also in a build that no longer offers them.

use crate::state::View;

/// Its code, which starts with a line that says what it is:
/// `// Calendar: what's on in the next 30 days`
#[derive(Clone, Copy, Debug)]
pub struct Extension {
    pub name: &'static str,
    /// For whoever decides whether to install it.
    pub about: &'static str,
    pub code: &'static str,
}

impl Extension {
    /// In a constant, so that a mistake in the first line stops the build.
    pub const fn new(code: &'static str) -> Extension {
        let b = code.as_bytes();
        assert!(b.len() > 3 && b[0] == b'/' && b[1] == b'/' && b[2] == b' ', "an extension starts with `// Name: what it is`");
        let mut colon = 3;
        while colon < b.len() && b[colon] != b':' && b[colon] != b'\n' {
            colon += 1;
        }
        assert!(colon > 3 && colon + 2 < b.len() && b[colon] == b':' && b[colon + 1] == b' ', "the first line needs a name, a colon and what it is");
        let mut end = colon + 2;
        while end < b.len() && b[end] != b'\n' {
            end += 1;
        }
        assert!(end > colon + 2, "the first line doesn't say what it is");
        let (line, _) = code.split_at(end);
        let (name, about) = line.split_at(colon);
        Extension { name: name.split_at(3).1, about: about.split_at(2).1, code }
    }

    /// Tells versions apart (FNV-1a).
    pub(crate) fn version(&self) -> u64 {
        self.code.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
    }

    /// Whether this app was once installed from here, and isn't one that someone made themselves with
    /// the same name. Before versions were kept, only its first line says so.
    pub(crate) fn made(&self, view: &View) -> bool {
        view.offered != 0 || view.code.strip_prefix("// ").and_then(|c| c.strip_prefix(self.name)).is_some_and(|c| c.starts_with(": "))
    }
}
