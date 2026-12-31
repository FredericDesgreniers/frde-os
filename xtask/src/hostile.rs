//! How long a hostile map or picture takes. It's here because tests in `sim` can't look at a clock.
use fos_json::json;
use fos_sim::tiles::{drawn, tiles_that_take_long, page};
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
        for (i, (zoom, tile)) in tiles_that_take_long().into_iter().enumerate() {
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

/// Nor is anything in the file of a picture, which can be tiny and say that it's enormous.
#[test]
fn a_file_only_takes_so_long() {
    use fos_picture::Picture;
    use fos_sim::photo::{many_zeros_in_few_bytes, png_of_compressed};
    let file = |w: i32, h: i32, in_seven_passes: bool| png_of_compressed(w, h, (16, 6, in_seven_passes), &many_zeros_in_few_bytes((8 * w as usize + 1) * h as usize + 258 * 9));
    std::thread::scope(|s| {
        for (i, file) in [file(7000, 7000, false), file(3500, 3500, true), file(30_000, 1600, false)].into_iter().enumerate() {
            s.spawn(move || {
                for room in [(3800, 2000), (60, 60)] {
                    let before = used();
                    let read = Picture::read(&file, room);
                    let took = used() - before;
                    println!("{took} ms for file {i} of {} bytes in {room:?}", file.len());
                    assert!(read.is_ok() && took < 1800, "{took} ms for file {i}");
                }
            });
        }
    });
}
