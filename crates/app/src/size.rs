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

struct Start(String, usize);
impl Write for Start {
    fn write_str(&mut self, s: &str) -> Result {
        let room = self.1 - self.0.len();
        self.0.push_str(&s[..s.floor_char_boundary(room)]);
        if s.len() > room { Err(core::fmt::Error) } else { Ok(()) }
    }
}

/// This as text, or its start and a sign that there was more.
pub fn start(v: &impl Display, most: usize) -> String {
    let mut out = Start(String::new(), most);
    if write!(out, "{v}").is_err() {
        out.0.push('…');
    }
    out.0
}
