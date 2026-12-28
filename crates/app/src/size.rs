//! Looking at how long something is as text, without making more of the text than
//! was asked for. Values can say in a few bytes what takes gigabytes to write: the
//! same text many times, or letters that JSON writes with six others.
use alloc::string::String;
use core::fmt::{Display, Result, Write};

struct Count(usize);
impl Write for Count {
    fn write_str(&mut self, s: &str) -> Result {
        self.0 = self.0.checked_sub(s.len()).ok_or(core::fmt::Error)?;
        Ok(())
    }
}

/// How long this is as text, unless that's more than `most`.
pub fn length(v: &impl Display, most: usize) -> Option<usize> {
    let mut left = Count(most);
    write!(left, "{v}").ok().map(|_| most - left.0)
}

/// A text that only gets so long. Writing more adds a sign that there was more, and fails.
pub struct Start(String, usize);
impl Start {
    pub fn new(most: usize) -> Self {
        Start(String::new(), most)
    }
    pub fn text(self) -> String {
        self.0
    }
}
impl Write for Start {
    fn write_str(&mut self, s: &str) -> Result {
        let room = self.1.saturating_sub(self.0.len());
        self.0.push_str(&s[..s.floor_char_boundary(room)]);
        if s.len() <= room {
            return Ok(());
        }
        self.0.push('…');
        self.1 = 0;
        Err(core::fmt::Error)
    }
}

/// This as text, or its start and a sign that there was more.
pub fn start(v: &impl Display, most: usize) -> String {
    let mut out = Start::new(most);
    let _ = write!(out, "{v}");
    out.0
}
