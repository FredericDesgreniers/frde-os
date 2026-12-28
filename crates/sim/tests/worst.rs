//! The most memory and work that maps can take, whatever a view or a tile says. It has a program of
//! its own, because all of it runs on the kernel's own heap, as in a machine.
use fos_harness::{Live, State};
use fos_ui::{layout_scrolled, Canvas, Fonts, Node, Op, Rect, Scene, Theme};
use fos_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    collections::BTreeMap,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::{Acquire, Relaxed, Release}},
    sync::{Mutex, MutexGuard, PoisonError},
};

mod cpu {
    pub struct Racy<T>(std::cell::UnsafeCell<T>);
    // SAFETY: `Machine` only lets one thread at a time use what is in it.
    unsafe impl<T> Sync for Racy<T> {}
    impl<T> Racy<T> {
        pub const fn new(v: T) -> Self {
            Racy(std::cell::UnsafeCell::new(v))
        }
        pub const fn get(&self) -> *mut T {
            self.0.get()
        }
    }
}
#[allow(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks, reason = "it's the kernel's own file")]
#[path = "../../kernel/src/heap.rs"]
mod heap;

/// The memory of a machine, with the heap that the kernel has, and how much of it was ever in use.
struct Machine {
    heap: heap::Heap,
    busy: AtomicBool,
    start: AtomicUsize,
    most: AtomicUsize,
    /// How many bytes are in use now, and the most since a test began to look.
    live: AtomicUsize,
    peak: AtomicUsize,
}
#[global_allocator]
static MACHINE: Machine = Machine { heap: heap::Heap::new(), busy: AtomicBool::new(false), start: AtomicUsize::new(0), most: AtomicUsize::new(0), live: AtomicUsize::new(0), peak: AtomicUsize::new(0) };
const MEMORY: usize = 1 << 30;

impl Machine {
    fn alone<R>(&self, f: impl FnOnce() -> R) -> R {
        while self.busy.swap(true, Acquire) {
            std::hint::spin_loop();
        }
        if self.start.load(Relaxed) == 0 {
            // SAFETY: nobody else knows of this memory. What isn't used of it isn't real.
            unsafe {
                let p = System.alloc(Layout::from_size_align_unchecked(MEMORY, 1 << 16)) as usize;
                self.heap.init(p, MEMORY);
                self.start.store(p, Relaxed);
            }
        }
        let out = f();
        self.busy.store(false, Release);
        out
    }
    fn used(&self, p: *mut u8, size: usize) -> *mut u8 {
        self.most.fetch_max((p as usize + size).saturating_sub(self.start.load(Relaxed)), Relaxed);
        self.peak.fetch_max(self.live.fetch_add(size, Relaxed) + size, Relaxed);
        p
    }
}

// SAFETY: the kernel's heap does all the work, for one thread at a time.
unsafe impl GlobalAlloc for Machine {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // SAFETY: as above.
        self.alone(|| self.used(unsafe { self.heap.alloc(l) }, l.size()))
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        self.live.fetch_sub(l.size(), Relaxed);
        self.alone(|| unsafe { self.heap.dealloc(p, l) })
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        self.live.fetch_sub(l.size(), Relaxed);
        self.alone(|| self.used(unsafe { self.heap.realloc(p, l, new) }, new))
    }
}

/// Each test counts all memory, so there is only one at a time.
fn alone() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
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
    let _alone = alone();
    MACHINE.most.store(0, Relaxed);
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
        let node: Node = fos_json::from_value(view.clone()).unwrap();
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
    // Someone pulls a map along for long, and each city has tiles of another size, first ever smaller
    // ones and then larger ones again.
    let mut fonts = Fonts::new();
    let sizes: Vec<usize> = (0..5).chain((0..5).rev()).map(|i| 520_000 >> i).collect();
    for (i, points) in sizes.into_iter().enumerate() {
        let mut line = vec![9, 0, 0];
        let mut n = points << 3 | 2;
        while n > 127 {
            line.push(n as u8 | 128);
            n >>= 7;
        }
        line.push(n as u8);
        line.extend([2u8, 2, 1, 1].iter().cycle().take(2 * points));
        let tile = tile("water", "lake", 3, &line, 1);
        let mut came = 0;
        for step in 0..60 {
            let node: Node = fos_json::from_value(json!({"type": "map", "height": 900, "center": [i * 5, step], "zoom": 14})).unwrap();
            layout_scrolled(&node, 900, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &BTreeMap::new());
            while let Some(id) = fonts.maps().wanted() {
                fonts.maps().put(id, Some(&tile));
                came += 1;
            }
        }
        assert!(came * points * 4 > 40 << 20, "it fills the store with this size");
    }
    let most = MACHINE.most.load(Relaxed) >> 20;
    println!("{most} MB");
    assert!(most < 200, "{most} MB");
}

/// A page of this width with only this map on it. All tiles that it asks for are these.
fn page(map: &Value, width: i32, fonts: &mut Fonts, tile: Option<&[u8]>) -> Scene {
    let (node, state): (Node, _) = (fos_json::from_value(map.clone()).unwrap(), State::default());
    loop {
        let scene = layout_scrolled(&node, width, fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &BTreeMap::new());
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

/// A small map in the middle of the tile that is so far to the east, and all in it.
fn in_a_tile(east: i32) -> Value {
    json!({"type": "map", "center": [-0.02197, (4278.5 + east as f64) / 8192.0 * 360.0 - 180.0], "zoom": 14.9, "height": 200})
}

/// What it looks like, with two pixels each way for each of the page.
fn drawn(scene: &Scene, w: i32, h: i32, fonts: &mut Fonts) -> Vec<u32> {
    let mut px = vec![0u32; (4 * w * h) as usize];
    scene.draw(&mut Canvas::sharp(&mut px, w, h, 2 * w as usize, 2), fonts, Rect::new(0, 0, w, h), 0);
    px
}

/// A view can make its map as large as it likes.
#[test]
fn a_picture_is_never_larger_than_the_screen() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let map = |height: i32| json!({"type": "map", "center": [54, 8], "zoom": 6, "height": height});
    // What else there is after a first picture stays.
    let scene = page(&map(200), 400, &mut fonts, None);
    drawn(&scene, 400, 200, &mut fonts);
    let before = MACHINE.live.load(Relaxed);
    let scene = page(&map(4000), 400, &mut fonts, None);
    MACHINE.peak.store(0, Relaxed);
    let mut px = vec![0u32; 4 * 400 * 200];
    // The middle of it, where there is a coast.
    scene.draw(&mut Canvas::sharp(&mut px, 400, 200, 800, 2), &mut fonts, Rect::new(0, 0, 400, 200), 1900);
    let more = MACHINE.peak.load(Relaxed).saturating_sub(before);
    assert!(px.iter().any(|p| *p != px[0]), "it's there");
    assert!(more < 6 << 20, "{more} bytes, and all of it would take 25 MB");
}

/// Tiles can have thousands of names each, and all of them can be in sight.
#[test]
fn only_the_first_names_are_kept() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let tile = tile("place", "city", 1, &[9, 16, 16], 6000);
    let scene = page(&json!({"type": "map", "center": [48, 8], "zoom": 14, "height": 3000}), 1500, &mut fonts, Some(&tile));
    let before = MACHINE.live.load(Relaxed);
    MACHINE.peak.store(0, Relaxed);
    drawn(&scene, 1500, 40, &mut fonts);
    let more = MACHINE.peak.load(Relaxed) - before;
    assert!(more < 6 << 20, "{more} bytes");
}

/// A street with a long name at a slant takes a large picture, and there is no end to such streets.
#[test]
fn pictures_of_names_only_take_so_much() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let scene = page(&in_a_tile(-1), 300, &mut fonts, Some(b""));
    let empty = drawn(&scene, 300, 200, &mut fonts);
    let mut before = 0;
    for i in 0..60 {
        let street = field(2, &[field(2, &[0, 0, 1, 1]), vec![3 << 3, 2], field(4, &[9, 15, 15, 10, 64, 64])].concat());
        let says = |text: &str| field(4, &field(1, text.as_bytes()));
        let name = format!("{i} {}", "Long ".repeat(15));
        let tile = field(3, &[field(1, b"transportation_name"), street, field(3, b"class"), field(3, b"name"), says("motorway"), says(&name), vec![5 << 3, 16]].concat());
        let scene = page(&in_a_tile(i), 300, &mut fonts, Some(&tile));
        assert!(drawn(&scene, 300, 200, &mut fonts) != empty, "its name is there");
        if i == 0 {
            before = MACHINE.live.load(Relaxed);
        }
    }
    let more = MACHINE.live.load(Relaxed).saturating_sub(before);
    assert!(more < 24 << 20, "{more} bytes");
}

/// Edges that all go from one side to the other, which is far too much to draw.
fn hog(layer: &str, class: &str, kind: u8) -> Vec<u8> {
    let line = [vec![9, 0, 0, 0x82, 0x89, 0x7a], [32u8, 32, 31, 31].repeat(125_000)].concat();
    tile(layer, class, kind, &line, 1)
}

/// What comes after too much work is left out of a tile.
#[test]
fn a_tile_only_takes_so_much_work() {
    let _alone = alone();
    let road = tile("transportation", "motorway", 2, &[9, 0, 16, 10, 32, 0], 1);
    let look = |data: &[u8]| {
        let mut fonts = Fonts::new();
        let scene = page(&in_a_tile(0), 300, &mut fonts, Some(data));
        drawn(&scene, 300, 200, &mut fonts)
    };
    assert!(look(&road) != look(b""), "it can be seen");
    // Water comes before roads.
    let hog = hog("water", "lake", 3);
    assert!(look(&[hog.clone(), road].concat()) == look(&hog), "nothing is left for it");
}

/// How many milliseconds of a processor this thread has used, whatever else the computer does.
fn used() -> u64 {
    let all = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    all.split(' ').next().unwrap().parse::<u64>().unwrap() / 1_000_000
}

/// However many tiles there are, however large the screen is, and wherever their points are.
#[test]
fn a_picture_only_takes_so_much_work() {
    let _alone = alone();
    // As many points as a tile can have, all in one corner, or from one side to the other.
    let many = |step: [u8; 4]| [vec![9, 0, 0, 0xc2, 0xbd, 0xa4, 2], step.repeat(299_500)].concat();
    let streets = {
        let street = field(2, &[field(2, &[0, 0, 1, 1]), vec![3 << 3, 2], field(4, &[9, 31, 31, 10, 64, 64])].concat());
        let says = |text: &str| field(4, &field(1, text.as_bytes()));
        field(3, &[field(1, b"transportation_name"), street.repeat(190_000), field(3, b"class"), field(3, b"name"), says("motorway"), says(&"Long name ".repeat(8)), vec![5 << 3, 16]].concat())
    };
    let hogs = [
        (14.0, hog("transportation", "path", 2)), (14.0, hog("transportation", "motorway", 2)),
        (14.0, tile("transportation", "motorway", 2, &many([2, 2, 1, 1]), 1)), (17.4, tile("transportation", "path", 2, &many([32, 32, 31, 31]), 1)),
        (17.4, tile("building", "", 3, &many([32, 32, 31, 31]), 1)), (14.0, tile("transportation", "motorway", 2, &[9, 0, 0, 10, 2, 2], 190_000)), (14.0, streets),
    ];
    for (i, (zoom, tile)) in hogs.iter().enumerate() {
        let mut fonts = Fonts::new();
        let map = |east: i32| json!({"type": "map", "center": [48, 8 + east], "zoom": zoom, "height": 2000});
        page(&map(0), 3800, &mut fonts, Some(tile));
        let scene = page(&map(1), 3800, &mut fonts, Some(tile));
        let before = used();
        let px = drawn(&scene, 3800, 2000, &mut fonts);
        let took = used() - before;
        // It takes about 400, and 3000 when only drawing counts as work.
        assert!(took < 1800, "{took} ms for tile {i}");
        if i == 0 {
            // Pictures are drawn from the top, and here nothing is on top of the ground.
            let plain = |y: usize| px[y * 7600 + 100..][..6000].iter().all(|p| *p == px[y * 7600 + 100]);
            assert!((0..200).any(|y| !plain(y)) && (3000..3800).all(plain), "nothing is left for the end");
        }
    }
}

/// Four maps on top of each other are more than there is room for. Some stay plain, and those that
/// don't aren't drawn again each time.
#[test]
fn maps_on_top_of_each_other_share_the_room() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let maps: Vec<_> = (0..4).map(|i| json!({"type": "map", "name": i.to_string(), "center": [48, 8], "zoom": 14, "height": 800})).collect();
    let scene = page(&json!({"type": "layers", "children": maps}), 1000, &mut fonts, None);
    let empty = MACHINE.live.load(Relaxed);
    let first = drawn(&scene, 1000, 800, &mut fonts);
    let before = MACHINE.live.load(Relaxed);
    let kept = (before - empty) as f64 / (4 * first.len()) as f64;
    assert!((2.9..3.2).contains(&kept), "{kept}: the picture of the page, and room for two of maps");
    MACHINE.peak.store(0, Relaxed);
    let again = drawn(&scene, 1000, 800, &mut fonts);
    let more = MACHINE.peak.load(Relaxed) - before - 4 * again.len();
    assert!(first == again && more < 500_000, "{more} bytes, and drawing one takes more than 1 MB");
}

/// How many rows the edges of all shapes on a map of this size cross, how many pixels are between their
/// ends, and how many outlines they have.
fn work(shapes: &Value, side: i32) -> (f64, f64, usize) {
    fn add(ops: &[Op], out: &mut (f64, f64, usize)) {
        for op in ops {
            match op {
                Op::Group { ops, .. } => add(ops, out),
                Op::Shape { rect, outlines, .. } => {
                    out.1 += rect.w as f64 * rect.h as f64;
                    for l in outlines {
                        // In 64 parts of a pixel.
                        out.0 += (0..l.len()).map(|i| (l[i].1 - l[(i + 1) % l.len()].1).abs() as f64 / 64.0).sum::<f64>();
                        out.2 += 1;
                    }
                }
                _ => {}
            }
        }
    }
    let map = json!({"type": "map", "center": [0, 0], "zoom": 8, "height": side, "width": side, "shapes": shapes});
    let mut out = (0.0, 0.0, 0);
    add(&page(&map, side, &mut Fonts::new(), None).ops, &mut out);
    out
}

/// Drawing takes as long as edges are high and as shapes are large. An app can make a path go up and
/// down thousands of times.
#[test]
fn shapes_only_take_so_much_work() {
    let _alone = alone();
    let zigzag: Vec<_> = (0..20_000).map(|i| [if i % 2 == 0 { 8.0 } else { -8.0 }, i as f64 * 0.0005 - 5.0]).collect();
    // From edge to edge, each time in a line of its own, so that no corner can go.
    let across: Vec<_> = (0..4000).map(|i| [if i % 2 == 0 { 12.0 } else { -12.0 }, i as f64 * 0.005 - 10.0]).collect();
    let apart: Vec<_> = (0..9000).map(|i| json!({"path": [[-8, i as f64 * 0.001 - 5.0], [8, i as f64 * 0.001 - 5.0]], "width": 3})).collect();
    // Each leaves a point in two corners of a map of 1000 by 1000, and nothing between them.
    let corners: Vec<_> = (0..6000).map(|_| json!({"path": [[2.74, -2.8], [2.8, 2.74], [-2.74, 2.8]], "width": 1})).collect();
    let circles: Vec<_> = (1..110).map(|i| json!({"circle": [0, 0, 500_000 + 1000 * i]})).collect();
    for shapes in [json!([{"path": zigzag, "width": 6}]), json!([{"path": zigzag}]), json!([{"path": across, "width": 1}]), json!(apart), json!(corners), json!(circles)] {
        for side in [1000, 4000] {
            let (rows, pixels, _) = work(&shapes, side);
            // An edge on each side of a line, and a little for its ends.
            assert!(rows < 1.25e6, "{rows} rows");
            assert!(pixels <= 2e8 * (side as f64 * side as f64 / 4e6).max(1.0), "{pixels} pixels");
        }
    }
    // One that is only long keeps all its corners.
    let route: Vec<_> = (0..3000).map(|i| [i as f64 * 0.002 - 3.0, (i % 7) as f64 * 0.01]).collect();
    assert_eq!(work(&json!([{"path": route, "width": 6}]), 2000).2, 2 * (3000 + 2999));
}
