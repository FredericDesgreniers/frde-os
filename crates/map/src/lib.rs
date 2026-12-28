//! Maps, without a pixel: where a place is on one, what a piece of it says, and
//! which pieces are kept.
//!
//! Owns: the projection, what part of the world a map shows, reading map tiles, and the store of those that were read.
//! Never: asks anyone for a tile, knows colours or pixels, or remembers where a map was moved to.
//! Instead: `effects` asks for tiles, `ui` draws them, and where a map is belongs in the log, through `harness`.
//! Distrusts: every tile, and every number that says where to look.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod atlas;
mod clip;
mod tile;
mod view;

pub use atlas::{Atlas, AT_ONCE};
pub use clip::{clip_area, clip_line, thin};
pub use tile::{Area, Damaged, Label, Mark, Part, Street, Tile, Way, SIDE};
pub use view::{apart, long, project, slant, unproject, Spot, TileId, View, DEEPEST, MOST_LAT, MOST_ZOOM};

/// The whole world, which is there without a network: Natural Earth's land,
/// lakes, borders and names, in the public domain.
pub const WORLD: &[u8] = include_bytes!("../../../assets/map/world.pbf");
