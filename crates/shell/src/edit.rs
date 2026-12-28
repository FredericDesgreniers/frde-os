//! What keys do to a line of text, the same in the prompt and in every input.
use alloc::string::{String, ToString};
use fos_ui::Selection;

/// The most bytes that fit in one line of text, and in an input that has more lines.
pub const LINE: usize = 2000;
pub const LINES: usize = 16 * 1024;

/// A place in the text, seen from the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
    /// Before this byte.
    At(usize),
}

/// Something you do to the text you're typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Insert(char),
    Move(To),
    /// Move, and select what is passed.
    Select(To),
    /// Erase what is selected, or else everything up to there.
    Erase(To),
    All,
    Copy,
    Cut,
    Paste,
}

/// Do `edit` to `text`, which can get `most` bytes long. `clip` is what was copied last.
pub fn apply(edit: Edit, text: &mut String, at: &mut Selection, clip: &mut Option<String>, most: usize) {
    *at = at.within(text);
    let marked = at.range();
    match edit {
        Edit::Insert(c) => insert(text, at, c.encode_utf8(&mut [0; 4]), most),
        Edit::Move(To::Left) if !marked.is_empty() => *at = Selection::at(marked.start),
        Edit::Move(To::Right) if !marked.is_empty() => *at = Selection::at(marked.end),
        Edit::Move(to) => *at = Selection::at(find(text, at.caret, to)),
        Edit::Select(to) => at.caret = find(text, at.caret, to),
        Edit::Erase(to) => {
            if marked.is_empty() {
                at.caret = find(text, at.caret, to);
            }
            insert(text, at, "", most);
        }
        Edit::All => *at = Selection::ALL.within(text),
        Edit::Copy | Edit::Cut if marked.is_empty() => {}
        Edit::Copy => *clip = Some(text[marked].to_string()),
        Edit::Cut => {
            *clip = Some(text[marked].to_string());
            insert(text, at, "", most);
        }
        Edit::Paste => insert(text, at, clip.as_deref().unwrap_or(""), most),
    }
}

/// Put `new` in the place of what is selected, as far as it fits.
fn insert(text: &mut String, at: &mut Selection, new: &str, most: usize) {
    let marked = at.range();
    let room = most.saturating_sub(text.len() - marked.len());
    let new = &new[..new.floor_char_boundary(room)];
    text.replace_range(marked.clone(), new);
    *at = Selection::at(marked.start + new.len());
}

fn find(text: &str, from: usize, to: To) -> usize {
    let (before, after) = text.split_at(from);
    let word = |c: char| c.is_alphanumeric();
    match to {
        To::Left => before.char_indices().next_back().map_or(0, |(i, _)| i),
        To::Right => from + after.chars().next().map_or(0, char::len_utf8),
        To::WordLeft => before.trim_end_matches(|c| !word(c)).trim_end_matches(word).len(),
        To::WordRight => text.len() - after.trim_start_matches(|c| !word(c)).trim_start_matches(word).len(),
        To::Start => 0,
        To::End => text.len(),
        To::At(place) => text.floor_char_boundary(place),
    }
}

/// The word around this place.
pub fn word_at(text: &str, place: usize) -> Selection {
    let (before, after) = text.split_at(Selection::at(place).within(text).caret);
    Selection {
        anchor: before.trim_end_matches(char::is_alphanumeric).len(),
        caret: text.len() - after.trim_start_matches(char::is_alphanumeric).len(),
    }
}
