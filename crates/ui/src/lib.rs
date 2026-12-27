//! Design and component system. A view is plain data ([`Node`]), so a model can
//! write one without being able to run code or draw outside its area.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod canvas;
mod glass;
mod layout;
mod node;
mod theme;

pub use canvas::{see_through, Canvas, Font, Fonts, Rect, Style};
pub use glass::{wallpaper, Blur, REACH};
pub use layout::{fill_action, layout, wrap, Data, FileRow, Hit, Op, Scene, Target, TimerRow};
pub use node::{Item, Node, Point, Shape, Tone, TreeError, MAX_DEPTH, MAX_NODES, MAX_TEXT};
pub use theme::Theme;
