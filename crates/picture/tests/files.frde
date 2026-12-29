//! Files of every sort against what another program reads in them, and files that mean harm.
//! `files` has each file next to what it should look like: red, green, blue and how solid.
use fos_picture::{fit, Kind, Picture};
use std::{fs, path::PathBuf};

fn files() -> Vec<(String, Vec<u8>, Vec<u8>)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files");
    let mut all: Vec<PathBuf> = fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e != "rgba")).collect();
    all.sort();
    let name = |f: &PathBuf| f.file_name().unwrap().to_str().unwrap().to_string();
    all.iter().map(|f| (name(f), fs::read(f).unwrap(), fs::read(f.with_extension("rgba")).unwrap())).collect()
}

fn parts(p: u32) -> [i32; 4] {
    [p >> 16 & 255, p >> 8 & 255, p & 255, 255 - (p >> 24)].map(|v| v as i32)
}

const ROOM: (i32, i32) = (10_000, 10_000);

/// How far apart they are at most, where it can be seen.
fn apart(p: &Picture, should: &[u8]) -> i32 {
    assert_eq!(p.px.len() * 4, should.len());
    let one = |(p, s): (&u32, &[u8])| {
        let (is, should) = (parts(*p), [s[0], s[1], s[2], s[3]].map(i32::from));
        if should[3] == 0 { is[3] } else { (0..4).map(|i| (is[i] - should[i]).abs()).max().unwrap() }
    };
    p.px.iter().zip(should.chunks(4)).map(one).max().unwrap()
}

#[test]
fn files_look_as_they_should() {
    let all = files();
    assert!(all.len() > 45, "{}", all.len());
    for (name, file, should) in all {
        let p = Picture::read(&file, ROOM).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!((p.w, p.h), p.size, "{name}");
        // Photos may be rounded in another way, and more so where colours are kept at half the size.
        let most = if !name.ends_with(".jpg") { 0 } else { 6 };
        assert!(apart(&p, &should) <= most, "{name}: {}", apart(&p, &should));
        assert_eq!(p.solid, should.chunks(4).all(|p| p[3] == 255), "{name}");
    }
}

#[test]
fn smaller_ones_are_the_average() {
    for (name, file, should) in files() {
        let whole = Picture::read(&file, ROOM).unwrap();
        for room in [(12, 500), (500, 7), (5, 5), (1, 1)] {
            let p = Picture::read(&file, room).unwrap();
            assert_eq!(((p.w, p.h), p.size, p.px.len() as i32), (fit(whole.size, room), whole.size, p.w * p.h), "{name}");
            // All of it in one number, weighed by how much can be seen: that hardly changes.
            let mean = |px: &[u32], i: usize| px.iter().map(|p| parts(*p)).map(|p| (p[i] * p[3]) as i64).sum::<i64>() / 255 / px.len() as i64;
            let real = |i: usize| should.chunks(4).map(|p| p[i] as i64 * p[3] as i64).sum::<i64>() / 255 / (should.len() / 4) as i64;
            (0..3).for_each(|i| assert!((mean(&p.px, i) - real(i)).abs() <= 6, "{name} in {room:?}: {} and {}", mean(&p.px, i), real(i)));
        }
    }
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        ((self.0 >> 33) as usize) % n
    }
}

/// Whatever a file says, it's read into the room that there is, or not at all.
#[test]
fn hostile_files() {
    let (all, mut r, mut read) = (files(), Rng(7), 0);
    for n in 0..30_000 {
        let (_, file, _) = &all[n % all.len()];
        let mut file = file.clone();
        for _ in 0..r.below(6) {
            let at = r.below(file.len());
            match r.below(4) {
                0 => file.truncate(at.max(1)),
                1 => file[at] = [0, 1, 0x7f, 0x80, 0xff][r.below(5)],
                2 => file[at] ^= 1 << r.below(8),
                // Most of what a file says about itself is at its start.
                _ => {
                    let at = r.below(file.len().min(64));
                    file[at] = r.below(256) as u8;
                }
            }
        }
        let room = [(40, 40), (1, 900), (3000, 2)][r.below(3)];
        if let Ok(p) = Picture::read(&file, room) {
            assert!(p.w <= room.0 && p.h <= room.1 && p.px.len() == (p.w * p.h) as usize, "{}: {room:?}, {:?}, {}x{}, {}", all[n % all.len()].0, p.size, p.w, p.h, p.px.len());
            read += 1;
        }
    }
    assert!(read > 5000, "{read}");
    for start in [&b""[..], b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff", b"GIF89a", b"RIFF0000WEBP", b"<svg/>"] {
        assert!(Picture::read(start, ROOM).is_err());
    }
}

/// A small file can say that it's enormous. That is refused before any memory is taken for it.
#[test]
fn enormous_ones_are_refused() {
    let change = |name: &str, at: usize, to: &[u8]| {
        let mut file = files().into_iter().find(|f| f.0 == name).unwrap().1;
        file[at..at + to.len()].copy_from_slice(to);
        assert!(Kind::of(&file).is_some());
        Picture::read(&file, (10, 10))
    };
    assert!(change("rgb8.png", 16, &[0, 0, 0x7f, 0xff, 0, 0, 0x7f, 0xff]).is_err());
    assert!(change("rgb8.png", 16, &[0xff; 8]).is_err());
    assert!(change("rgb8-woven.png", 16, &[0, 0, 0x20, 0, 0, 0, 0x20, 0]).is_err());
    assert!(change("plain.gif", 6, &[0xff; 4]).is_err());
    let sof = files().into_iter().find(|f| f.0 == "photo-steps.jpg").unwrap().1.windows(2).position(|w| w == [0xff, 0xc2]).unwrap();
    assert!(change("photo-steps.jpg", sof + 5, &[0x20, 0, 0x20, 0]).is_err());
}
