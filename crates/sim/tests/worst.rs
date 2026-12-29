//! The most memory and work that maps and pictures can take, whatever a view, a tile or a file says. It has a program of
//! its own, because all of it runs on the kernel's own heap, as in a machine.
use fos_harness::{Live, State};
use fos_ui::{layout_scrolled, Canvas, Fonts, Node, Op, Rect, Theme};
use fos_json::{json, Value};
use fos_sim::{photo::png, tiles::{drawn, field, hog, page, tile}};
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
    /// How many were ever asked for, also if they were given back at once.
    asked: AtomicUsize,
}
#[global_allocator]
static MACHINE: Machine = Machine { heap: heap::Heap::new(), busy: AtomicBool::new(false), start: AtomicUsize::new(0), most: AtomicUsize::new(0), live: AtomicUsize::new(0), peak: AtomicUsize::new(0), asked: AtomicUsize::new(0) };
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
        self.asked.fetch_add(size, Relaxed);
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
                    let scene = layout_scrolled(&node, (1900, 0), &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &boxes);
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
            layout_scrolled(&node, (900, 0), &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &BTreeMap::new());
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

/// A small map in the middle of the tile that is so far to the east, and all in it.
fn in_a_tile(east: i32) -> Value {
    json!({"type": "map", "center": [-0.02197, (4278.5 + east as f64) / 8192.0 * 360.0 - 180.0], "zoom": 14.9, "height": 200})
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

/// However many tiles there are, and however large the screen is. How long it takes is tested in `xtask`.
#[test]
fn a_picture_only_takes_so_much_work() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let scene = page(&json!({"type": "map", "center": [48, 8], "zoom": 14, "height": 1000}), 1900, &mut fonts, Some(&hog("transportation", "path", 2)));
    let px = drawn(&scene, 1900, 1000, &mut fonts);
    // Pictures are drawn from the top, and here nothing is on top of the ground.
    let plain = |y: usize| px[y * 3800 + 100..][..3000].iter().all(|p| *p == px[y * 3800 + 100]);
    assert!((0..200).any(|y| !plain(y)) && (1500..1900).all(plain), "nothing is left for the end");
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

/// Maps take turns to be large. What was large once doesn't keep the memory of that.
#[test]
fn a_map_that_gets_smaller_gives_back_its_room() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let mut px = vec![0u32; 4 * 1000 * 800];
    let mut empty = None;
    for turn in 0..8 {
        let maps: Vec<_> = (0..4).map(|i| json!({"type": "map", "name": i.to_string(), "center": [48, 8], "zoom": 14, "height": if i == turn % 4 { 800 } else { 260 }})).collect();
        let scene = page(&json!({"type": "layers", "children": maps}), 1000, &mut fonts, None);
        let empty = *empty.get_or_insert(MACHINE.live.load(Relaxed));
        MACHINE.peak.store(0, Relaxed);
        scene.draw(&mut Canvas::sharp(&mut px, 1000, 800, 2000, 2), &mut fonts, Rect::new(0, 0, 1000, 800), 0);
        // Also halfway, when one has grown and another is still to be drawn.
        let kept = [&MACHINE.live, &MACHINE.peak].map(|n| (n.load(Relaxed) - empty) as f64 / (4 * px.len()) as f64);
        assert!(kept.iter().all(|k| (1.9..2.1).contains(k)), "{kept:?} screens after {turn} turns");
    }
}

/// A page with a foot is drawn in two parts, and maps in both share the same room.
#[test]
fn maps_in_all_parts_of_a_picture_share_the_room() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let maps: Vec<_> = (0..4).map(|i| json!({"type": "map", "name": i.to_string(), "center": [48, 8], "zoom": 14, "height": 800})).collect();
    let scene = page(&json!({"type": "box", "children": maps}), 1000, &mut fonts, None);
    let parts: Vec<_> = (0..4).map(|i| (Rect::new(0, 0, 1000, 800), 800 * i)).collect();
    let mut px = vec![0u32; 4 * 1000 * 800];
    let empty = MACHINE.live.load(Relaxed);
    let mut kept = 0;
    for again in [false, true] {
        let before = MACHINE.asked.load(Relaxed);
        let mut c = Canvas::sharp(&mut px, 1000, 800, 2000, 2);
        let all = scene.parts(&c, &mut fonts, &parts);
        parts.iter().for_each(|(area, scroll)| all.draw(&mut c, &mut fonts, *area, *scroll));
        // Drawing one again drops its old picture first, so the most at one time wouldn't show that.
        let more = MACHINE.asked.load(Relaxed) - before;
        assert!(!again || more < 500_000, "{more} bytes, and drawing one takes more than 1 MB");
        kept = MACHINE.live.load(Relaxed) - empty;
    }
    let kept = kept as f64 / (4 * px.len()) as f64;
    assert!((1.9..2.2).contains(&kept), "{kept}: room for two");
}

/// Something small that is drawn after a page, such as a button over it, doesn't make its maps start over.
#[test]
fn a_button_beside_a_page_leaves_its_maps() {
    let _alone = alone();
    let mut fonts = Fonts::new();
    let maps: Vec<_> = (0..10).map(|i| json!({"type": "map", "name": i.to_string(), "center": [48, 8], "zoom": 14, "height": 140})).collect();
    let button = page(&json!({"type": "box", "height": 40, "fill": "card"}), 40, &mut fonts, None);
    let scene = page(&json!({"type": "box", "children": maps}), 1000, &mut fonts, None);
    let mut px = vec![0u32; 4 * 1000 * 1400];
    let mut asked = [0; 2];
    for n in &mut asked {
        let before = MACHINE.asked.load(Relaxed);
        let mut c = Canvas::sharp(&mut px, 1000, 1400, 2000, 2);
        scene.draw(&mut c, &mut fonts, Rect::new(0, 0, 1000, 1400), 0);
        button.draw(&mut c, &mut fonts, Rect::new(0, 0, 40, 40), 0);
        *n = MACHINE.asked.load(Relaxed) - before;
    }
    assert!(asked[0] > 10_000_000 && asked[1] < 500_000, "{asked:?} bytes");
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

/// Files that say they are as large as may be, on a page that is full of them, on the sharpest screen.
#[test]
fn pictures_only_take_so_much_memory() {
    let _alone = alone();
    let before = MACHINE.live.load(Relaxed);
    MACHINE.peak.store(0, Relaxed);
    let state = State::default();
    let rows = |w: usize, h: usize| vec![0u8; (w.div_ceil(8) + 1) * h];
    let whole = |file: &[u8], w: u16, h: u16| {
        let mut file = file.to_vec();
        let at = file.windows(2).position(|w| w[0] == 0xff && [0xc0, 0xc2].contains(&w[1])).unwrap();
        file[at + 5..at + 9].copy_from_slice(&[h.to_be_bytes(), w.to_be_bytes()].concat());
        file
    };
    let files = [
        png(7000, 7000, (1, 0, false), &rows(7000, 7000)),
        // It has to be taken apart as a whole.
        png(3500, 3500, (1, 0, true), &vec![0; 2 << 20]),
        png(1600, 30_000, (1, 0, false), &rows(1600, 30_000)),
        whole(include_bytes!("../../picture/tests/files/photo-steps.jpg"), 3500, 3500),
        whole(include_bytes!("../../picture/tests/files/photo.jpg"), 7000, 7000),
    ];
    let pictures = |more: Value| -> Vec<Value> {
        (0..20).map(|n| {
            let mut p = json!({"type": "picture", "src": format!("https://a.test/{n}"), "label": "x"});
            p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            p
        }).collect()
    };
    let views = [
        json!({"type": "box", "gap": 0, "children": pictures(json!({}))}),
        json!({"type": "box", "flow": "wrap", "gap": 0, "children": pictures(json!({"width": 300, "height": 300}))}),
        json!({"type": "box", "scroll": 4000, "children": pictures(json!({"width": 4000, "height": 4000}))}),
    ];
    for (i, view) in views.iter().enumerate() {
        // Many at once take only time.
        let files = if i == 1 { &files[4..] } else { &files[..] };
        let node: Node = fos_json::from_value(view.clone()).unwrap();
        node.validate(&mut |_| Ok(())).unwrap();
        for (j, file) in files.iter().enumerate() {
            let mut fonts = Fonts::new();
            let mut px = vec![0u32; 2 * 1900 * 2 * 1000];
            let mut asked = 0;
            for step in 0..8 {
                let scene = layout_scrolled(&node, (1900, 0), &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None, &BTreeMap::new());
                scene.draw(&mut Canvas::sharp(&mut px, 1900, 1000, 3800, 2), &mut fonts, Rect::new(0, 0, 1900, 1000), step / 4 * 1500);
                while let Some(from) = fonts.pictures().wanted() {
                    fonts.pictures().put(&from, Some(file));
                    asked += 1;
                }
                fonts.pictures().pass(1000);
            }
            println!("view {i}, file {j}: {asked} asked, {} MB so far", (MACHINE.peak.load(Relaxed) - before) >> 20);
            assert!(asked > 0 && asked <= [9, 20, 1][i], "view {i}, file {j}: {asked} asked, some of them again and again");
        }
    }
    let most = (MACHINE.peak.load(Relaxed) - before) >> 20;
    assert!(most < 194, "{most} MB");
}
