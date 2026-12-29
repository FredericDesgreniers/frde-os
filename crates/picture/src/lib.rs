//! Pictures from elsewhere: reading PNG, JPEG and GIF files, and keeping those
//! that were read.
//!
//! A file is only ever read into the size that it's shown at, so a large photo
//! takes no more memory than its place on the screen.
//!
//! Owns: what is in a picture's file, making it smaller, and the store of those that were read.
//! Never: asks anyone for a file, knows where a picture is on the screen, or draws.
//! Instead: `effects` asks for files, and `ui` says what is in sight and draws it.
//! Distrusts: every file, whatever it says about itself.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod album;
mod gif;
mod jpeg;
mod png;
mod shrink;

pub use album::{Album, AT_ONCE};

use alloc::vec::Vec;
use shrink::{turned, Shrink};

/// The most pixels of a file. The cameras of phones stay below it.
const MOST_PIXELS: usize = 50_000_000;
/// The most of one that has to be read as a whole before it can be made smaller.
const MOST_WHOLE: usize = 12_500_000;
/// The most that is kept of one: all of a large, sharp screen. One that is drawn larger is a little blurred.
const MOST_KEPT: i64 = 6 << 20;
/// The longest side. One that is longer is meant to break something.
const LONGEST: usize = 30_000;

/// A file that isn't a picture, or not one that we can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
}

impl Kind {
    /// What a file says it is with its first bytes. Its name could say anything.
    pub fn of(data: &[u8]) -> Option<Kind> {
        match data {
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(Kind::Png),
            [0xff, 0xd8, 0xff, ..] => Some(Kind::Jpeg),
            [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some(Kind::Gif),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// How large the file's is.
    pub size: (i32, i32),
    /// How large this is, which is smaller if there was less room.
    pub w: i32,
    pub h: i32,
    /// `0xttrrggbb`, from the top left. `tt` is how much can be seen through it.
    pub px: Vec<u32>,
    /// Nothing can be seen through any of it.
    pub solid: bool,
}

impl Picture {
    /// Read a file, as large as fits in `room`, and never larger than it is or than any screen.
    pub fn read(data: &[u8], room: (i32, i32)) -> Result<Picture, Damaged> {
        match Kind::of(data).ok_or(Damaged)? {
            Kind::Png => png::read(data, room),
            Kind::Jpeg => jpeg::read(data, room),
            Kind::Gif => gif::read(data, room),
        }
    }
}

/// How large a picture gets in this room. It keeps its shape, and is never larger than it is.
pub fn fit(size: (i32, i32), room: (i32, i32)) -> (i32, i32) {
    let (w, h) = (size.0.max(1) as i64, size.1.max(1) as i64);
    let (rw, rh) = ((room.0.max(1) as i64).min(w), (room.1.max(1) as i64).min(h));
    let (a, b) = if rw * h <= rh * w { (rw, (h * rw + w / 2) / w) } else { ((w * rh + h / 2) / h, rh) };
    (a.max(1) as i32, b.max(1) as i32)
}

/// How much of it is worth to keep, for this room.
fn kept(size: (i32, i32), room: (i32, i32)) -> (i32, i32) {
    let (mut w, mut h) = fit(size, room);
    while w as i64 * h as i64 > MOST_KEPT {
        (w, h) = ((w - w / 16).max(1), (h - h / 16).max(1));
    }
    (w, h)
}

/// Whether a picture may be this large, if at most so many pixels are fine.
fn sane(w: usize, h: usize, most: usize) -> Result<(), Damaged> {
    let fine = (1..=LONGEST).contains(&w) && (1..=LONGEST).contains(&h) && w * h <= most;
    if fine { Ok(()) } else { Err(Damaged) }
}
