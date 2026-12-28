//! The most memory that maps can take, whatever a view or a tile says. It has a program of its own,
//! because it counts all that is allocated in it.
use fos_harness::{Live, State};
use fos_ui::{layout_scrolled, Canvas, Fonts, Node, Rect, Theme};
use serde_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

/// Counts like the heap of the kernel, where each block has a power of two as its size and is only
/// used again for others of that size.
struct Counting;
static NOW: [AtomicUsize; 48] = [const { AtomicUsize::new(0) }; 48];
static MOST: [AtomicUsize; 48] = [const { AtomicUsize::new(0) }; 48];

fn class(l: Layout) -> usize {
    l.size().max(l.align()).max(16).next_power_of_two().trailing_zeros() as usize
}

// SAFETY: the system's does all the work, and gets exactly what was asked for.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let n = NOW[class(l)].fetch_add(1, Relaxed) + 1;
        MOST[class(l)].fetch_max(n, Relaxed);
        // SAFETY: as above.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW[class(l)].fetch_sub(1, Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static HEAP: Counting = Counting;

fn megabytes() -> usize {
    MOST.iter().enumerate().map(|(i, n)| n.load(Relaxed) << i).sum::<usize>() >> 20
}

fn field(n: u8, value: &[u8]) -> Vec<u8> {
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
fn tile(layer: &str, class: &str, kind: u8, geometry: &[u8], times: usize) -> Vec<u8> {
    let one = field(2, &[field(2, &[0, 0, 1, 1]), vec![3 << 3, kind], field(4, geometry)].concat());
    let says = |text: &str| field(4, &field(1, text.as_bytes()));
    let extent = vec![5 << 3, 16];
    field(3, &[field(1, layer.as_bytes()), one.repeat(times), field(3, b"class"), field(3, b"name"), says(class), says(&"Long name ".repeat(8)), extent].concat())
}

/// A machine has 512 MB, and maps are only a part of what it does.
#[test]
fn maps_only_take_so_much_memory() {
    let state = State::default();
    let edges: Vec<u8> = [vec![9, 0, 0, 0x82, 0x89, 0x7a], [0u8, 32, 0, 31].repeat(125_000)].concat();
    let tiles = [
        tile("transportation_name", "motorway", 2, &[9, 0, 0, 10, 31, 31], 90_000),
        tile("place", "city", 1, &[9, 16, 16], 100_000),
        tile("transportation", "path", 2, &edges, 1),
    ];
    let zigzag: Vec<_> = (0..4900).map(|i| [if i % 2 == 0 { 80 } else { -80 }, i % 170]).collect();
    let map = |name: &str, more: Value| {
        let mut m = json!({"type": "map", "name": name, "center": [48, 8], "zoom": 16.4, "height": 4000});
        m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        m
    };
    let shapes = json!({"shapes": [{"path": zigzag, "width": 9}], "zoom": 3, "center": [0, 0]});
    let four = |more: &Value| ["a", "b", "c", "d"].iter().map(|n| map(n, more.clone())).collect::<Vec<_>>();
    let views = [
        json!({"type": "box", "scroll": 4000, "height": 1000, "children": [map("a", json!({"width": 4000}))]}),
        json!({"type": "row", "children": four(&json!({}))}),
        json!({"type": "row", "children": four(&shapes)}),
    ];
    for view in &views {
        let node: Node = serde_json::from_value(view.clone()).unwrap();
        node.validate(&mut |_| Ok(())).unwrap();
        for tile in &tiles {
            let mut fonts = Fonts::new();
            let mut px = vec![0u32; 2 * 1900 * 2 * 1000];
            let mut asked = 0;
            for scroll in [0, 1500] {
                loop {
                    let boxes = BTreeMap::from([(0, (scroll, scroll))]);
                    let scene = layout_scrolled(&node, 1900, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &boxes);
                    let before = asked;
                    while let Some(id) = fonts.maps().wanted() {
                        fonts.maps().put(id, Some(tile));
                        asked += 1;
                    }
                    if before == asked {
                        scene.draw(&mut Canvas::sharp(&mut px, 1900, 1000, 3800, 2), &mut fonts, Rect::new(0, 0, 1900, 1000), scroll);
                        break;
                    }
                }
            }
            assert!(asked > 0 && asked < 400, "{asked} tiles");
        }
    }
    let most = megabytes();
    println!("{most} MB");
    assert!(most < 220, "{most} MB");
}
