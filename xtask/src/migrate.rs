//! Brings a disk image from before there was history up to date. The old one is
//! kept next to it, and only replaced once the new one is known to be right.
use fos_harness::convert;
use fos_log::{old, BlockDevice, IoError, BLOCK};
use std::{fs::{self, File}, os::unix::{fs::FileExt, net::UnixStream}, path::Path};

/// A disk image. Reads and writes go to the file as they are.
pub struct Image(pub File);

impl BlockDevice for Image {
    fn blocks(&self) -> u64 {
        self.0.metadata().map_or(0, |m| m.len() / BLOCK as u64)
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        self.0.read_exact_at(buf, block * BLOCK as u64).map_err(|_| IoError)
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        self.0.write_all_at(buf, block * BLOCK as u64).map_err(|_| IoError)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.0.sync_data().map_err(|_| IoError)
    }
}

/// Bring the disk up to date if it's an old one.
pub fn migrate(path: &Path, size: u64) -> Result<(), String> {
    // Opened for reading only, so nothing can change it.
    let Ok(file) = File::open(path) else { return Ok(()) };
    let mut from = Image(file);
    if !old::is_old(&mut from) {
        return Ok(());
    }
    if UnixStream::connect(path.with_file_name("qmp")).is_ok() {
        return Err("this computer is running already".into());
    }
    let new = path.with_extension("new");
    let file = File::options().read(true).write(true).create(true).truncate(true).open(&new).map_err(|e| e.to_string())?;
    file.set_len(size).map_err(|e| e.to_string())?;
    let salt = std::time::UNIX_EPOCH.elapsed().map_or(1, |d| d.as_nanos() as u64 | 1);
    convert(&mut from, Image(file), salt)?;
    let backup = path.with_file_name("disk-before-history.img");
    fs::rename(path, &backup).and_then(|()| fs::rename(&new, path)).map_err(|e| e.to_string())?;
    println!("Your disk now keeps history. The old one is still there: {}", backup.display());
    Ok(())
}

#[cfg(test)]
#[test]
fn an_old_disk_becomes_a_new_one() {
    use fos_harness::{Actor, Body, Event, Moment, Runtime, State};
    let dir = std::env::temp_dir().join(format!("fos-migrate-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("disk.img");
    let open = || File::options().read(true).write(true).open(&path).unwrap();
    // As the old version left it: a snapshot without files kept apart, and some events.
    let mut state = State::default();
    let event = |n: u64| {
        let body = Body::FileWritten { path: format!("f{}", n % 7), content: format!("content {n}") };
        Event { at: 1000 * n, by: Actor::User, body }
    };
    (1..=50).for_each(|n| state.apply(&event(n)));
    let snapshot = serde_json::to_vec(&state).unwrap();
    let events: Vec<_> = (51..=90).map(event).collect();
    events.iter().for_each(|e| state.apply(e));
    let raw: Vec<_> = events.iter().map(|e| serde_json::to_vec(e).unwrap()).collect();
    // One copy is damaged, which must not matter.
    let mut bytes = vec![0; 4 << 20];
    for (at, block) in old::write(1024, &snapshot, 51, &raw) {
        bytes[at as usize * BLOCK..][..BLOCK].copy_from_slice(&block);
    }
    bytes[(1 << 20) + 100] ^= 1;
    fs::write(&path, &bytes).unwrap();

    migrate(&path, 64 << 20).unwrap();
    assert!(fs::read(dir.join("disk-before-history.img")).unwrap() == bytes, "the old disk was changed");
    let mut rt = Runtime::open(Image(open()), 100_000).ok().unwrap().0;
    assert_eq!((rt.state().events, &rt.state().files), (91, &state.files));
    assert_eq!(&*rt.past(Moment::Event(60)).unwrap().files["f4"].content, "content 60");
    // Doing it again changes nothing.
    drop(rt);
    let before = fs::read(&path).unwrap();
    migrate(&path, 64 << 20).unwrap();
    assert!(fs::read(&path).unwrap() == before);
    fs::remove_dir_all(&dir).unwrap();
}
