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

mod arrange;
mod canvas;
mod draw;
mod geo;
mod glass;
mod ink;
mod layout;
mod maps;
mod markdown;
mod node;
mod panes;
mod picture;
mod preset;
mod prim;
mod theme;

pub use canvas::{see_through, Canvas, Font, Fonts, Rect, Style};
pub use fos_picture::Album;
pub use fos_map::{Spot, TileId, View};
pub use geo::{Drawn, Map, Marker, MAX_MARKERS};
pub use glass::{unfocus, wallpaper, REACH};
pub use layout::{clock, fill_action, breaks, layout, layout_scrolled, span, stops, wrap, wrap_well, Data, FileRow, Hit, InputLine, Op, Parts, Said, Scene, Selection, Target, TimerRow, What};
pub use maps::{Maps, Moved};
pub use node::{At, Item, Node, Point, Shape, Tone, TreeError, MAX_DEPTH, MAX_NODES, MAX_POINTS, MAX_TEXT};
pub use draw::{icon_names, TURNS};
pub use picture::Picture;
pub use preset::{amount, card, roomy, to_end};
pub use prim::{Align, Cell, Fill, Flow, Frame, Gap, Icon, Pad, Place, Pos, Size, Span, Text, Tracks, SIZES};
pub use theme::{Theme, FACES};
