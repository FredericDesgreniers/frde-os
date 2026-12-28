//! Tiles of maps from a server that means harm, and pages that show them.
use fos_harness::{Live, State};
use fos_json::Value;
use fos_ui::{layout_scrolled, Canvas, Fonts, Node, Rect, Scene, Theme};
use std::collections::BTreeMap;

pub fn field(n: u8, value: &[u8]) -> Vec<u8> {
    let (mut out, mut long) = (vec![n << 3 | 2], value.len());
    while long > 127 {
        out.push(long as u8 | 128);
        long >>= 7;
    }
    out.push(long as u8);
    out.extend(value);
    out
}

/// A tile of this many of the same thing, all with one long name.
pub fn tile(layer: &str, class: &str, kind: u8, geometry: &[u8], times: usize) -> Vec<u8> {
    let one = field(2, &[field(2, &[0, 0, 1, 1]), vec![3 << 3, kind], field(4, geometry)].concat());
    let says = |text: &str| field(4, &field(1, text.as_bytes()));
    let extent = vec![5 << 3, 16];
    field(3, &[field(1, layer.as_bytes()), one.repeat(times), field(3, b"class"), field(3, b"name"), says(class), says(&"Long name ".repeat(8)), extent].concat())
}

/// Edges that all go from one side to the other, which is far too much to draw.
pub fn hog(layer: &str, class: &str, kind: u8) -> Vec<u8> {
    let line = [vec![9, 0, 0, 0x82, 0x89, 0x7a], [32u8, 32, 31, 31].repeat(125_000)].concat();
    tile(layer, class, kind, &line, 1)
}

/// All kinds that take long, and how close one has to be to see it.
pub fn hogs() -> Vec<(f64, Vec<u8>)> {
    // As many points as a tile can have, all in one corner, or from one side to the other.
    let many = |step: [u8; 4]| [vec![9, 0, 0, 0xc2, 0xbd, 0xa4, 2], step.repeat(299_500)].concat();
    let streets = {
        let street = field(2, &[field(2, &[0, 0, 1, 1]), vec![3 << 3, 2], field(4, &[9, 31, 31, 10, 64, 64])].concat());
        let says = |text: &str| field(4, &field(1, text.as_bytes()));
        field(3, &[field(1, b"transportation_name"), street.repeat(190_000), field(3, b"class"), field(3, b"name"), says("motorway"), says(&"Long name ".repeat(8)), vec![5 << 3, 16]].concat())
    };
    vec![
        (14.0, hog("transportation", "path", 2)), (14.0, hog("transportation", "motorway", 2)),
        (14.0, tile("transportation", "motorway", 2, &many([2, 2, 1, 1]), 1)), (17.4, tile("transportation", "path", 2, &many([32, 32, 31, 31]), 1)),
        (17.4, tile("building", "", 3, &many([32, 32, 31, 31]), 1)), (14.0, tile("transportation", "motorway", 2, &[9, 0, 0, 10, 2, 2], 190_000)), (14.0, streets),
    ]
}

/// A page of this width with only this map on it. All tiles that it asks for are these.
pub fn page(map: &Value, width: i32, fonts: &mut Fonts, tile: Option<&[u8]>) -> Scene {
    let (node, state): (Node, _) = (fos_json::from_value(map.clone()).unwrap(), State::default());
    loop {
        let scene = layout_scrolled(&node, (width, 0), fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &BTreeMap::new());
        let mut came = false;
        while let Some(id) = tile.and_then(|_| fonts.maps().wanted()) {
            fonts.maps().put(id, tile);
            came = true;
        }
        if !came {
            return scene;
        }
    }
}

/// What it looks like, with two pixels each way for each of the page.
pub fn drawn(scene: &Scene, w: i32, h: i32, fonts: &mut Fonts) -> Vec<u32> {
    let mut px = vec![0u32; (4 * w * h) as usize];
    scene.draw(&mut Canvas::sharp(&mut px, w, h, 2 * w as usize, 2), fonts, Rect::new(0, 0, w, h), 0);
    px
}
