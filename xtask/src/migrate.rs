//! Brings a disk image from before there was history up to date. The old one is
//! kept next to it, and only replaced once the new one is known to be right.
use fos_harness::copy_from_before_history;
use fos_log::{old, BlockDevice, IoError, BLOCK};
use std::{fs::{self, File}, os::unix::{fs::{FileExt, MetadataExt}, net::UnixStream}, path::Path};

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

/// Whether these are two names of one file, as when a conversion was interrupted.
fn same_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    id(a).is_some() && id(a) == id(b)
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
    copy_from_before_history(&mut from, Image(file), salt)?;
    // The old disk gets its second name first, so whenever this stops, a whole one is in place.
    let backup = path.with_file_name("disk-before-history.img");
    if same_file(path, &backup) {
        fs::remove_file(&backup).map_err(|e| e.to_string())?;
    }
    fs::hard_link(path, &backup).map_err(|e| format!("the old disk can't be kept as {}: {e}", backup.display()))?;
    fs::rename(&new, path).map_err(|e| e.to_string())?;
    println!("Your disk now keeps history. The old one is still there: {}", backup.display());
    Ok(())
}

#[cfg(test)]
#[test]
fn an_old_disk_becomes_a_new_one() {
    use fos_harness::{Actor, Body, Event, Moment, State};
    let dir = std::env::temp_dir().join(format!("fos-migrate-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("disk.img");
    let open = || File::options().read(true).write(true).open(&path).unwrap();
    // As the old version left it: a snapshot without files kept apart, and some events.
    let mut state = State::default();
    let event = |n: u64| {
        let body = Body::FileWritten { path: format!("f{}", n % 7), content: format!("content {n}"), is_an_answer_that_nobody_asked_to_keep: false, of: vec![] };
        Event { at: 1000 * n, by: Actor::User, cause: None, asker: None, screen: 0, body }
    };
    (1..=50).for_each(|n| state.apply(&event(n)));
    let snapshot = fos_json::to_vec(&state);
    let events: Vec<_> = (51..=90).map(event).collect();
    events.iter().for_each(|e| state.apply(e));
    let raw: Vec<_> = events.iter().map(fos_json::to_vec).collect();
    // One copy is damaged, which must not matter.
    let mut bytes = vec![0; 4 << 20];
    for (at, block) in old::write(1024, &snapshot, 51, &raw) {
        bytes[at as usize * BLOCK..][..BLOCK].copy_from_slice(&block);
    }
    bytes[(1 << 20) + 100] ^= 1;
    fs::write(&path, &bytes).unwrap();

    // Whatever an earlier try left behind when it was stopped isn't in the way.
    fs::write(dir.join("disk.new"), "half").unwrap();
    fs::hard_link(&path, dir.join("disk-before-history.img")).unwrap();
    migrate(&path, 64 << 20).unwrap();
    assert!(fs::read(dir.join("disk-before-history.img")).unwrap() == bytes, "the old disk was changed");
    let mut rt = fos_sim::open(Image(open()), 100_000, fos_sim::EXTENSIONS).ok().unwrap().0;
    assert_eq!((rt.state().events, &rt.state().files), (91, &state.files));
    assert_eq!(&*rt.past(Moment::Event(60)).unwrap().files["f4"].content, "content 60");
    // Doing it again changes nothing.
    drop(rt);
    let before = fs::read(&path).unwrap();
    migrate(&path, 64 << 20).unwrap();
    assert!(fs::read(&path).unwrap() == before);
    // Someone puts the old disk back. The one that was kept isn't lost, and neither is this.
    fs::write(&path, &bytes[..]).unwrap();
    assert!(migrate(&path, 64 << 20).unwrap_err().contains("can't be kept"));
    assert!(fs::read(&path).unwrap() == bytes);
    fs::remove_dir_all(&dir).unwrap();
}
