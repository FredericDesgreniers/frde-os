//! Design and component system. A view is plain data ([`Node`]), so a model can
//! write one without being able to run code or draw outside its area.
//!
//! Owns: components, design tokens, layout, text and drawing.
//! Never: knows about commands or apps, asks for live data except through `Data`, or does anything when clicked.
//! Instead: pages go in `shell`, app code in `app`, what a click does in `harness`.
//! Distrusts: every tree of components, whoever wrote it.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod canvas;
mod glass;
mod layout;
mod node;
mod theme;

pub use canvas::{mix, see_through, Canvas, Font, Fonts, Rect, Style};
pub use glass::{wallpaper, Blur, REACH, SPREAD};
pub use layout::{fill_action, breaks, layout, span, stops, wrap, Data, FileRow, Hit, Op, Scene, Selection, Target, TimerRow};
pub use node::{Item, Node, Point, Shape, Tone, TreeError, MAX_DEPTH, MAX_NODES, MAX_TEXT};
pub use theme::Theme;
