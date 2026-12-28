//! How long a hostile map takes. It's here because tests in `sim` can't look at a clock.
use fos_json::json;
use fos_sim::tiles::{drawn, hogs, page};
use fos_ui::Fonts;

/// How many milliseconds of a processor this thread has used, whatever else the computer does.
fn used() -> u64 {
    let all = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    all.split(' ').next().unwrap().parse::<u64>().unwrap() / 1_000_000
}

/// Nothing in a tile is worth more than a moment, however many points it has, wherever they are, and
/// however large the screen is. The kernel does nothing else in the meantime.
#[test]
fn a_picture_only_takes_so_long() {
    std::thread::scope(|s| {
        for (i, (zoom, tile)) in hogs().into_iter().enumerate() {
            s.spawn(move || {
                let mut fonts = Fonts::new();
                let map = |east: i32| json!({"type": "map", "center": [48, 8 + east], "zoom": zoom, "height": 2000});
                page(&map(0), 3800, &mut fonts, Some(&tile));
                let scene = page(&map(1), 3800, &mut fonts, Some(&tile));
                let before = used();
                drawn(&scene, 3800, 2000, &mut fonts);
                let took = used() - before;
                println!("{took} ms for tile {i}");
                // It takes about 500, and 3000 when only drawing counts as work.
                assert!(took < 1800, "{took} ms for tile {i}");
            });
        }
    });
}
