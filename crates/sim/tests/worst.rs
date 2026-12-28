//! The most memory that maps can take, whatever a view or a tile says. It has a program of its own,
//! because all of it runs on the kernel's own heap, as in a machine.
use fos_harness::{Live, State};
use fos_ui::{layout_scrolled, Canvas, Fonts, Node, Rect, Theme};
use serde_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    collections::BTreeMap,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::{Acquire, Relaxed, Release}},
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
}
#[global_allocator]
static MACHINE: Machine = Machine { heap: heap::Heap::new(), busy: AtomicBool::new(false), start: AtomicUsize::new(0), most: AtomicUsize::new(0) };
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
        // SAFETY: as above.
        self.alone(|| unsafe { self.heap.dealloc(p, l) })
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        // SAFETY: as above.
        self.alone(|| self.used(unsafe { self.heap.realloc(p, l, new) }, new))
    }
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
            let node: Node = serde_json::from_value(json!({"type": "map", "height": 900, "center": [i * 5, step], "zoom": 14})).unwrap();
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
